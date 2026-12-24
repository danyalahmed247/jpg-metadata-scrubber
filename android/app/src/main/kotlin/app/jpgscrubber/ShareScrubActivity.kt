package app.jpgscrubber

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.IntentCompat
import androidx.lifecycle.lifecycleScope
import app.jpgscrubber.bridge.ScrubberNativeBridge
import app.jpgscrubber.storage.MediaStoreOutputWriter
import app.jpgscrubber.storage.OutputPreferences
import app.jpgscrubber.storage.ReadOnlyUriReader
import app.jpgscrubber.storage.ShareCacheWriter
import app.jpgscrubber.ui.ShareScrubSheet
import app.jpgscrubber.ui.ShareScrubUiState
import app.jpgscrubber.ui.UiFormatters
import app.jpgscrubber.ui.theme.JpgScrubberTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.scrubber_ffi.FfiInspectionReport

private data class ScrubbedShareItem(
    val displayName: String,
    val cleanedBytes: ByteArray,
    val bytesRemoved: Long,
    val pixelsVerified: Boolean,
    val inspection: FfiInspectionReport?,
)

/**
 * Translucent OS Share-Sheet target activity that inspects & scrubs shared JPEGs
 * entirely in memory without mutating originals, then offers 1-tap Share or Gallery Save.
 */
class ShareScrubActivity : ComponentActivity() {

    private var uiState by mutableStateOf<ShareScrubUiState>(ShareScrubUiState.Processing(0))
    private var scrubbedItems: List<ScrubbedShareItem> = emptyList()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val inboundUris = extractSharedUris(intent)
        if (inboundUris.isEmpty()) {
            uiState = ShareScrubUiState.Error("No JPEG images were provided in the share intent.")
        } else {
            uiState = ShareScrubUiState.Processing(inboundUris.size)
            scrubInboundUris(inboundUris)
        }

        setContent {
            JpgScrubberTheme(transparentSystemBars = true) {
                ShareScrubSheet(
                    state = uiState,
                    onShareCleanCopy = { shareCleanCopies() },
                    onSaveToGallery = { saveCleanCopiesToGallery() },
                    onDismiss = { finish() },
                )
            }
        }
    }

    private fun extractSharedUris(intent: Intent?): List<Uri> {
        if (intent == null) return emptyList()
        val result = LinkedHashSet<Uri>()

        when (intent.action) {
            Intent.ACTION_SEND -> {
                IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
                    ?.let { result.add(it) }
                intent.clipData?.let { clip ->
                    for (i in 0 until clip.itemCount) {
                        clip.getItemAt(i).uri?.let { result.add(it) }
                    }
                }
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
                    ?.let { result.addAll(it) }
                if (result.isEmpty()) {
                    intent.clipData?.let { clip ->
                        for (i in 0 until clip.itemCount) {
                            clip.getItemAt(i).uri?.let { result.add(it) }
                        }
                    }
                }
            }
        }
        return result.toList()
    }

    private fun scrubInboundUris(uris: List<Uri>) {
        val prefsRepo = OutputPreferences(applicationContext)
        val reader = ReadOnlyUriReader(applicationContext)

        lifecycleScope.launch {
            val prefs = withContext(Dispatchers.IO) { prefsRepo.preferences.first() }
            val results = mutableListOf<ScrubbedShareItem>()
            var failed = 0
            var firstError: String? = null

            withContext(Dispatchers.Default) {
                for (uri in uris) {
                    val outcome = runCatching {
                        val info = reader.resolveMetadata(uri)
                        val rawBytes = reader.readAllBytes(uri)
                        val inspection = ScrubberNativeBridge.inspectMedia(rawBytes).getOrNull()
                        val cleaned = ScrubberNativeBridge.cleanMedia(
                            data = rawBytes,
                            verifyPixels = prefs.verifyPixelsEnabled,
                        ).getOrThrow()
                        ScrubbedShareItem(
                            displayName = info.displayName,
                            cleanedBytes = cleaned.cleanedBytes,
                            bytesRemoved = cleaned.report.bytesRemoved.toLong(),
                            pixelsVerified = cleaned.verification?.identical == true,
                            inspection = inspection,
                        )
                    }
                    outcome.onSuccess { results.add(it) }
                        .onFailure { err ->
                            failed++
                            if (firstError == null) firstError = err.message
                        }
                }
            }

            if (results.isEmpty()) {
                uiState = ShareScrubUiState.Error(
                    firstError ?: "Failed to scrub shared image(s).",
                )
                return@launch
            }

            scrubbedItems = results
            val totalRemoved = results.sumOf { it.bytesRemoved }
            val allVerified = results.all { it.pixelsVerified }
            val categorySummary = if (results.size == 1) {
                UiFormatters.summarizeRemovedCategories(results.first().inspection)
            } else {
                "metadata from ${results.size} JPEGs"
            }

            val summaryLine = buildString {
                append("Removed $categorySummary (-${UiFormatters.formatBytes(totalRemoved)})")
                if (allVerified) {
                    append(" · SHA-256 Pixels Identical ✓")
                }
            }

            uiState = ShareScrubUiState.Ready(
                fileCount = results.size,
                summaryLine = summaryLine,
                pixelsVerified = allVerified,
                failedCount = failed,
            )
        }
    }

    private fun shareCleanCopies() {
        val current = scrubbedItems
        if (current.isEmpty()) return

        val writer = ShareCacheWriter(applicationContext)
        lifecycleScope.launch {
            val shareUris = withContext(Dispatchers.IO) {
                writer.purgeExpired()
                current.map { item ->
                    writer.writeForSharing(item.cleanedBytes, item.displayName)
                }
            }

            val shareIntent = if (shareUris.size == 1) {
                Intent(Intent.ACTION_SEND).apply {
                    type = "image/jpeg"
                    putExtra(Intent.EXTRA_STREAM, shareUris.first())
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
            } else {
                Intent(Intent.ACTION_SEND_MULTIPLE).apply {
                    type = "image/jpeg"
                    putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(shareUris))
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
            }

            startActivity(Intent.createChooser(shareIntent, "Share Clean Copy"))
            finish()
        }
    }

    private fun saveCleanCopiesToGallery() {
        val current = scrubbedItems
        val readyState = uiState as? ShareScrubUiState.Ready ?: return
        if (current.isEmpty() || readyState.isSaving) return

        uiState = readyState.copy(isSaving = true)
        val writer = MediaStoreOutputWriter(applicationContext)

        lifecycleScope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    current.map { item ->
                        writer.writeNewJpeg(
                            cleanedBytes = item.cleanedBytes,
                            displayName = item.displayName,
                        )
                    }
                }
            }

            result.onSuccess { saved ->
                val message = if (saved.size == 1) {
                    "Saved new copy to ${saved.first().displayPath}"
                } else {
                    "Saved ${saved.size} new copies to ${OutputPreferences.DEFAULT_GALLERY_RELATIVE_PATH}"
                }
                Toast.makeText(this@ShareScrubActivity, message, Toast.LENGTH_SHORT).show()
                uiState = readyState.copy(isSaving = false, savedMessage = message)
            }.onFailure { err ->
                Toast.makeText(
                    this@ShareScrubActivity,
                    "Save failed: ${err.message}",
                    Toast.LENGTH_LONG,
                ).show()
                uiState = readyState.copy(isSaving = false)
            }
        }
    }
}
