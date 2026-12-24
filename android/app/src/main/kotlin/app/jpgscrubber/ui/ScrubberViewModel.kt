package app.jpgscrubber.ui

import android.app.Application
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.jpgscrubber.bridge.ScrubberEngine
import app.jpgscrubber.bridge.ScrubberNativeBridge
import app.jpgscrubber.model.BatchSummary
import app.jpgscrubber.model.MediaItem
import app.jpgscrubber.model.OutputMode
import app.jpgscrubber.model.ScrubItemState
import app.jpgscrubber.storage.MediaStoreOutputWriter
import app.jpgscrubber.storage.OutputPreferences
import app.jpgscrubber.storage.ReadOnlyUriReader
import app.jpgscrubber.storage.SafFolderWriter
import app.jpgscrubber.storage.SavedOutputResult
import app.jpgscrubber.storage.ShareCacheWriter
import app.jpgscrubber.storage.UserPreferences
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import java.util.UUID

/**
 * Abstraction over Android I/O so [ScrubberBatchController] can be unit-tested on the JVM.
 */
interface ScrubberStorageGateway {
    fun readBytes(uri: String): ByteArray
    fun resolveFile(uri: String): Triple<String, Long, String?>
    fun discoverTree(treeUri: String, excludeTreeUri: String?): List<Triple<String, String, Pair<Long, String?>>>
    fun writeOutput(
        prefs: UserPreferences,
        inputUri: String,
        displayName: String,
        relativeSubdir: String?,
        cleanedBytes: ByteArray,
    ): Pair<String, String>
    fun writeForShare(displayName: String, cleanedBytes: ByteArray): String
    fun purgeExpiredShareCache()
}

/**
 * Pure Kotlin state machine managing queuing, read-only inspection,
 * memory-bounded batch scrubbing, and non-destructive saving.
 */
class ScrubberBatchController(
    private val engine: ScrubberEngine,
    private val storage: ScrubberStorageGateway,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
    private val computeDispatcher: CoroutineDispatcher = Dispatchers.Default,
) {
    private val _items = MutableStateFlow<List<MediaItem>>(emptyList())
    val items: StateFlow<List<MediaItem>> = _items.asStateFlow()

    private val _isProcessing = MutableStateFlow(false)
    val isProcessing: StateFlow<Boolean> = _isProcessing.asStateFlow()

    private val _summary = MutableStateFlow(BatchSummary())
    val summary: StateFlow<BatchSummary> = _summary.asStateFlow()

    companion object {
        const val ULTRA_HIGH_MP_THRESHOLD = 48.0

        /**
         * Adaptive concurrency rule matching the v1.1.0 memory budget:
         * - 4 permits when `verifyPixels == false`
         * - 2 permits when `verifyPixels == true` and max image <= 48 MP
         * - 1 permit when `verifyPixels == true` and any image > 48 MP
         */
        fun computeConcurrencyPermits(
            verifyPixels: Boolean,
            items: List<MediaItem>,
        ): Int {
            if (!verifyPixels) return 4
            val hasUltraHighRes = items.any { (it.estimatedMegapixels ?: 0.0) > ULTRA_HIGH_MP_THRESHOLD }
            return if (hasUltraHighRes) 1 else 2
        }
    }

    suspend fun enqueueUris(uris: List<String>) {
        if (uris.isEmpty()) return
        val newItems = withContext(ioDispatcher) {
            uris.map { uri ->
                val (name, size, subdir) = storage.resolveFile(uri)
                MediaItem(
                    id = UUID.randomUUID().toString(),
                    sourceUri = uri,
                    displayName = name,
                    sizeBytes = size,
                    relativeSubdir = subdir,
                    state = ScrubItemState.Inspecting,
                )
            }
        }
        _items.update { current ->
            val existingUris = current.map { it.sourceUri }.toSet()
            current + newItems.filterNot { it.sourceUri in existingUris }
        }
        recomputeSummary()
        inspectPendingItems(newItems)
    }

    suspend fun enqueueTree(treeUri: String, excludeTreeUri: String?) {
        val discovered = withContext(ioDispatcher) {
            storage.discoverTree(treeUri, excludeTreeUri).map { (uri, name, sizeAndSubdir) ->
                MediaItem(
                    id = UUID.randomUUID().toString(),
                    sourceUri = uri,
                    displayName = name,
                    sizeBytes = sizeAndSubdir.first,
                    relativeSubdir = sizeAndSubdir.second,
                    state = ScrubItemState.Inspecting,
                )
            }
        }
        if (discovered.isEmpty()) return
        _items.update { current ->
            val existingUris = current.map { it.sourceUri }.toSet()
            current + discovered.filterNot { it.sourceUri in existingUris }
        }
        recomputeSummary()
        inspectPendingItems(discovered)
    }

    private suspend fun inspectPendingItems(targets: List<MediaItem>) = coroutineScope {
        val semaphore = Semaphore(4)
        targets.map { item ->
            async {
                semaphore.withPermit {
                    val outcome = runCatching {
                        val bytes = withContext(ioDispatcher) { storage.readBytes(item.sourceUri) }
                        withContext(computeDispatcher) {
                            engine.inspectMedia(bytes).getOrThrow()
                        }
                    }
                    updateItem(item.id) { current ->
                        outcome.fold(
                            onSuccess = { report ->
                                current.copy(
                                    format = report.format,
                                    state = ScrubItemState.Ready(report),
                                )
                            },
                            onFailure = { err ->
                                current.copy(
                                    state = ScrubItemState.Failed(err.message ?: "Inspection failed"),
                                )
                            },
                        )
                    }
                }
            }
        }.awaitAll()
    }

    suspend fun cleanAll(prefs: UserPreferences) {
        val targets = _items.value.filter { it.state is ScrubItemState.Ready }
        if (targets.isEmpty() || _isProcessing.value) return

        _isProcessing.value = true
        try {
            val permits = computeConcurrencyPermits(prefs.verifyPixelsEnabled, targets)
            val semaphore = Semaphore(permits)
            coroutineScope {
                targets.map { item ->
                    async {
                        semaphore.withPermit {
                            val inspection = (item.state as? ScrubItemState.Ready)?.report
                            updateItem(item.id) { it.copy(state = ScrubItemState.Cleaning(inspection)) }

                            val outcome = runCatching {
                                val rawBytes = withContext(ioDispatcher) {
                                    storage.readBytes(item.sourceUri)
                                }
                                val cleaned = withContext(computeDispatcher) {
                                    engine.cleanMedia(rawBytes, prefs.verifyPixelsEnabled).getOrThrow()
                                }
                                val saved = withContext(ioDispatcher) {
                                    storage.writeOutput(
                                        prefs = prefs,
                                        inputUri = item.sourceUri,
                                        displayName = item.displayName,
                                        relativeSubdir = item.relativeSubdir,
                                        cleanedBytes = cleaned.cleanedBytes,
                                    )
                                }
                                cleaned to saved
                            }

                            updateItem(item.id) { current ->
                                outcome.fold(
                                    onSuccess = { (cleaned, saved) ->
                                        current.copy(
                                            format = cleaned.format,
                                            state = ScrubItemState.Cleaned(
                                                inspection = inspection,
                                                report = cleaned.report,
                                                verification = cleaned.verification,
                                                outputUri = saved.first,
                                                outputDisplayPath = saved.second,
                                            ),
                                        )
                                    },
                                    onFailure = { err ->
                                        current.copy(
                                            state = ScrubItemState.Failed(
                                                message = err.message ?: "Cleaning failed",
                                                inspection = inspection,
                                            ),
                                        )
                                    },
                                )
                            }
                        }
                    }
                }.awaitAll()
            }
        } finally {
            _isProcessing.value = false
        }
    }

    suspend fun cleanForShare(verifyPixels: Boolean): List<String> {
        val targets = _items.value.filter { it.state is ScrubItemState.Ready }
        if (targets.isEmpty() || _isProcessing.value) return emptyList()

        _isProcessing.value = true
        val sharedUris = mutableListOf<String>()
        try {
            val permits = computeConcurrencyPermits(verifyPixels, targets)
            val semaphore = Semaphore(permits)
            val results = coroutineScope {
                targets.map { item ->
                    async {
                        semaphore.withPermit {
                            val inspection = (item.state as? ScrubItemState.Ready)?.report
                            updateItem(item.id) { it.copy(state = ScrubItemState.Cleaning(inspection)) }

                            val outcome = runCatching {
                                val rawBytes = withContext(ioDispatcher) { storage.readBytes(item.sourceUri) }
                                val cleaned = withContext(computeDispatcher) {
                                    engine.cleanMedia(rawBytes, verifyPixels).getOrThrow()
                                }
                                val shareUri = withContext(ioDispatcher) {
                                    storage.writeForShare(item.displayName, cleaned.cleanedBytes)
                                }
                                cleaned to shareUri
                            }

                            outcome.onSuccess { (cleaned, shareUri) ->
                                updateItem(item.id) { current ->
                                    current.copy(
                                        format = cleaned.format,
                                        state = ScrubItemState.Cleaned(
                                            inspection = inspection,
                                            report = cleaned.report,
                                            verification = cleaned.verification,
                                            outputUri = shareUri,
                                            outputDisplayPath = "Ephemeral share cache",
                                        ),
                                    )
                                }
                            }.onFailure { err ->
                                updateItem(item.id) { current ->
                                    current.copy(
                                        state = ScrubItemState.Failed(
                                            message = err.message ?: "Share scrub failed",
                                            inspection = inspection,
                                        ),
                                    )
                                }
                            }
                            outcome.getOrNull()?.second
                        }
                    }
                }.awaitAll()
            }
            sharedUris.addAll(results.filterNotNull())
        } finally {
            _isProcessing.value = false
        }
        return sharedUris
    }

    fun removeItem(id: String) {
        _items.update { list -> list.filterNot { it.id == id } }
        recomputeSummary()
    }

    fun clearQueue() {
        if (_isProcessing.value) return
        _items.value = emptyList()
        recomputeSummary()
    }

    private fun updateItem(id: String, transform: (MediaItem) -> MediaItem) {
        _items.update { list ->
            list.map { if (it.id == id) transform(it) else it }
        }
        recomputeSummary()
    }

    private fun recomputeSummary() {
        val list = _items.value
        var ready = 0
        var cleaning = 0
        var cleaned = 0
        var failed = 0
        var bytesRemoved = 0L
        var allVerified = true
        var sawCleaned = false

        for (item in list) {
            when (val s = item.state) {
                ScrubItemState.Inspecting -> Unit
                is ScrubItemState.Ready -> ready++
                is ScrubItemState.Cleaning -> cleaning++
                is ScrubItemState.Cleaned -> {
                    cleaned++
                    sawCleaned = true
                    bytesRemoved += s.report.bytesRemoved.toLong()
                    if (s.verification?.identical != true) {
                        allVerified = false
                    }
                }
                is ScrubItemState.Failed -> failed++
            }
        }

        _summary.value = BatchSummary(
            totalCount = list.size,
            readyCount = ready,
            cleaningCount = cleaning,
            cleanedCount = cleaned,
            failedCount = failed,
            totalBytesRemoved = bytesRemoved,
            allPixelsVerified = sawCleaned && allVerified,
        )
    }
}

/**
 * Android ViewModel wiring [ScrubberBatchController], [OutputPreferences],
 * read-only URI ingestion, and non-destructive output writers.
 */
class ScrubberViewModel(application: Application) : AndroidViewModel(application) {

    private val outputPreferences = OutputPreferences(application)
    private val reader = ReadOnlyUriReader(application)
    private val mediaStoreWriter = MediaStoreOutputWriter(application)
    private val safWriter = SafFolderWriter(application)
    private val shareCacheWriter = ShareCacheWriter(application)

    private val gateway = object : ScrubberStorageGateway {
        override fun readBytes(uri: String): ByteArray = reader.readAllBytes(Uri.parse(uri))

        override fun resolveFile(uri: String): Triple<String, Long, String?> {
            val info = reader.resolveMetadata(Uri.parse(uri))
            return Triple(info.displayName, info.sizeBytes, info.relativeSubdir)
        }

        override fun discoverTree(
            treeUri: String,
            excludeTreeUri: String?,
        ): List<Triple<String, String, Pair<Long, String?>>> =
            reader.discoverJpegsInTree(
                Uri.parse(treeUri),
                excludeTreeUri?.let(Uri::parse),
            ).map { info ->
                Triple(info.uri.toString(), info.displayName, info.sizeBytes to info.relativeSubdir)
            }

        override fun writeOutput(
            prefs: UserPreferences,
            inputUri: String,
            displayName: String,
            relativeSubdir: String?,
            cleanedBytes: ByteArray,
        ): Pair<String, String> {
            val result: SavedOutputResult = when (prefs.outputMode) {
                OutputMode.MEDIA_STORE_GALLERY -> mediaStoreWriter.writeNewJpeg(
                    cleanedBytes = cleanedBytes,
                    displayName = displayName,
                    baseRelativePath = prefs.defaultGalleryRelativePath,
                    relativeSubdir = relativeSubdir,
                )
                OutputMode.CUSTOM_SAF_FOLDER -> {
                    val treeUri = Uri.parse(
                        requireNotNull(prefs.customSafTreeUri) { "No custom SAF folder configured." }
                    )
                    safWriter.writeNewJpeg(
                        treeUri = treeUri,
                        inputUri = Uri.parse(inputUri),
                        cleanedBytes = cleanedBytes,
                        desiredName = displayName,
                    )
                }
            }
            return result.uri.toString() to result.displayPath
        }

        override fun writeForShare(displayName: String, cleanedBytes: ByteArray): String =
            shareCacheWriter.writeForSharing(cleanedBytes, displayName).toString()

        override fun purgeExpiredShareCache() {
            shareCacheWriter.purgeExpired()
        }
    }

    val controller = ScrubberBatchController(
        engine = ScrubberNativeBridge,
        storage = gateway,
    )

    val items: StateFlow<List<MediaItem>> = controller.items
    val isProcessing: StateFlow<Boolean> = controller.isProcessing
    val summary: StateFlow<BatchSummary> = controller.summary

    private val _preferences = MutableStateFlow(UserPreferences())
    val preferences: StateFlow<UserPreferences> = _preferences.asStateFlow()

    init {
        viewModelScope.launch(Dispatchers.IO) {
            gateway.purgeExpiredShareCache()
        }
        viewModelScope.launch {
            outputPreferences.preferences.collect { prefs ->
                _preferences.value = prefs
            }
        }
    }

    fun addUris(uris: List<Uri>) {
        viewModelScope.launch { controller.enqueueUris(uris.map(Uri::toString)) }
    }

    fun addFolder(treeUri: Uri) {
        val exclude = _preferences.value.customSafTreeUri
        viewModelScope.launch { controller.enqueueTree(treeUri.toString(), exclude) }
    }

    fun cleanAll() {
        val prefs = _preferences.value
        viewModelScope.launch { controller.cleanAll(prefs) }
    }

    fun cleanAndShare(onReady: (List<Uri>) -> Unit) {
        val verify = _preferences.value.verifyPixelsEnabled
        viewModelScope.launch {
            val uris = controller.cleanForShare(verify).map(Uri::parse)
            if (uris.isNotEmpty()) onReady(uris)
        }
    }

    fun setVerifyPixels(enabled: Boolean) {
        viewModelScope.launch { outputPreferences.setVerifyPixelsEnabled(enabled) }
    }

    fun setCustomSafFolder(treeUri: Uri) {
        viewModelScope.launch { outputPreferences.setCustomSafFolder(treeUri.toString()) }
    }

    fun resetOutputToGallery() {
        viewModelScope.launch { outputPreferences.resetToGalleryAlbum() }
    }

    fun removeItem(id: String) = controller.removeItem(id)

    fun clearQueue() = controller.clearQueue()
}

