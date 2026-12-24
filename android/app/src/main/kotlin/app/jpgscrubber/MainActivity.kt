package app.jpgscrubber

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.MediaStore
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.jpgscrubber.ui.InspectorBottomSheet
import app.jpgscrubber.ui.QueueScreen
import app.jpgscrubber.ui.ScrubberViewModel
import app.jpgscrubber.ui.SettingsSheet
import app.jpgscrubber.ui.theme.JpgScrubberTheme

class MainActivity : ComponentActivity() {

    private val viewModel: ScrubberViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        setContent {
            JpgScrubberTheme {
                val items by viewModel.items.collectAsStateWithLifecycle()
                val summary by viewModel.summary.collectAsStateWithLifecycle()
                val isProcessing by viewModel.isProcessing.collectAsStateWithLifecycle()
                val preferences by viewModel.preferences.collectAsStateWithLifecycle()

                var inspectedItemId by remember { mutableStateOf<String?>(null) }
                var showSettings by remember { mutableStateOf(false) }

                val photoPickerLauncher = rememberLauncherForActivityResult(
                    contract = ActivityResultContracts.PickMultipleVisualMedia(),
                ) { uris ->
                    if (uris.isNotEmpty()) viewModel.addUris(uris)
                }

                val filePickerLauncher = rememberLauncherForActivityResult(
                    contract = ActivityResultContracts.OpenMultipleDocuments(),
                ) { uris ->
                    if (uris.isNotEmpty()) {
                        uris.forEach { uri ->
                            runCatching {
                                contentResolver.takePersistableUriPermission(
                                    uri,
                                    Intent.FLAG_GRANT_READ_URI_PERMISSION,
                                )
                            }
                        }
                        viewModel.addUris(uris)
                    }
                }

                val inputFolderLauncher = rememberLauncherForActivityResult(
                    contract = ActivityResultContracts.OpenDocumentTree(),
                ) { treeUri ->
                    if (treeUri != null) {
                        runCatching {
                            contentResolver.takePersistableUriPermission(
                                treeUri,
                                Intent.FLAG_GRANT_READ_URI_PERMISSION,
                            )
                        }
                        viewModel.addFolder(treeUri)
                    }
                }

                val outputFolderLauncher = rememberLauncherForActivityResult(
                    contract = ActivityResultContracts.OpenDocumentTree(),
                ) { treeUri ->
                    if (treeUri != null) {
                        val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or
                            Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                        runCatching {
                            contentResolver.takePersistableUriPermission(treeUri, flags)
                        }.onFailure {
                            Toast.makeText(
                                this@MainActivity,
                                "Could not persist folder permission",
                                Toast.LENGTH_SHORT,
                            ).show()
                        }
                        viewModel.setCustomSafFolder(treeUri)
                    }
                }

                QueueScreen(
                    items = items,
                    summary = summary,
                    isProcessing = isProcessing,
                    preferences = preferences,
                    onSelectPhotos = {
                        photoPickerLauncher.launch(
                            PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                        )
                    },
                    onSelectFiles = {
                        filePickerLauncher.launch(arrayOf("image/jpeg"))
                    },
                    onSelectFolder = {
                        inputFolderLauncher.launch(null)
                    },
                    onChangeOutputFolder = {
                        outputFolderLauncher.launch(null)
                    },
                    onResetOutputFolder = {
                        viewModel.resetOutputToGallery()
                    },
                    onOpenOutputFolder = {
                        openGalleryAlbum()
                    },
                    onToggleVerifyPixels = { enabled ->
                        viewModel.setVerifyPixels(enabled)
                    },
                    onCleanAll = {
                        viewModel.cleanAll()
                    },
                    onCleanAndShare = {
                        viewModel.cleanAndShare { sharedUris ->
                            launchShareSheet(sharedUris)
                        }
                    },
                    onClearQueue = {
                        viewModel.clearQueue()
                    },
                    onRemoveItem = { id ->
                        viewModel.removeItem(id)
                    },
                    onInspectItem = { item ->
                        inspectedItemId = item.id
                    },
                    onOpenSettings = {
                        showSettings = true
                    },
                )

                val inspectedItem = inspectedItemId?.let { id -> items.find { it.id == id } }
                if (inspectedItem != null) {
                    InspectorBottomSheet(
                        item = inspectedItem,
                        onDismiss = { inspectedItemId = null },
                    )
                }

                if (showSettings) {
                    SettingsSheet(
                        preferences = preferences,
                        onSetVerifyPixels = { viewModel.setVerifyPixels(it) },
                        onChangeFolderClick = {
                            outputFolderLauncher.launch(null)
                        },
                        onResetToGalleryClick = {
                            viewModel.resetOutputToGallery()
                        },
                        onDismiss = { showSettings = false },
                    )
                }
            }
        }
    }

    private fun openGalleryAlbum() {
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, "image/*")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { startActivity(intent) }.onFailure {
            Toast.makeText(this, "Saved in Pictures/JPGScrubber", Toast.LENGTH_SHORT).show()
        }
    }

    private fun launchShareSheet(uris: List<Uri>) {
        if (uris.isEmpty()) return
        val shareIntent = if (uris.size == 1) {
            Intent(Intent.ACTION_SEND).apply {
                type = "image/jpeg"
                putExtra(Intent.EXTRA_STREAM, uris.first())
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        } else {
            Intent(Intent.ACTION_SEND_MULTIPLE).apply {
                type = "image/jpeg"
                putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(uris))
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        }
        startActivity(Intent.createChooser(shareIntent, "Share Clean Copy"))
    }
}
