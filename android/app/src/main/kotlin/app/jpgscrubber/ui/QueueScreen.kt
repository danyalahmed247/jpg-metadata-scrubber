package app.jpgscrubber.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddPhotoAlternate
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.CleaningServices
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.CreateNewFolder
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.FolderOpen
import androidx.compose.material.icons.automirrored.filled.InsertDriveFile
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.Restore
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.jpgscrubber.model.BatchSummary
import app.jpgscrubber.model.MediaItem
import app.jpgscrubber.model.OutputMode
import app.jpgscrubber.model.ScrubItemState
import app.jpgscrubber.storage.UserPreferences
import app.jpgscrubber.ui.theme.ScrubberTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.scrubber_ffi.FfiInspectionReport

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QueueScreen(
    items: List<MediaItem>,
    summary: BatchSummary,
    isProcessing: Boolean,
    preferences: UserPreferences,
    onSelectPhotos: () -> Unit,
    onSelectFiles: () -> Unit,
    onSelectFolder: () -> Unit,
    onChangeOutputFolder: () -> Unit,
    onResetOutputFolder: () -> Unit,
    onOpenOutputFolder: () -> Unit,
    onToggleVerifyPixels: (Boolean) -> Unit,
    onCleanAll: () -> Unit,
    onCleanAndShare: () -> Unit,
    onClearQueue: () -> Unit,
    onRemoveItem: (String) -> Unit,
    onInspectItem: (MediaItem) -> Unit,
    onOpenSettings: () -> Unit,
) {
    Scaffold(
        topBar = {
            Column {
                TopAppBar(
                    title = {
                        Text(
                            text = "JPG Scrubber",
                            fontWeight = FontWeight.Bold,
                        )
                    },
                    actions = {
                        IconButton(onClick = onOpenSettings) {
                            Icon(Icons.Default.Settings, contentDescription = "Settings")
                        }
                    },
                    colors = TopAppBarDefaults.topAppBarColors(
                        containerColor = MaterialTheme.colorScheme.background,
                    ),
                )
                TrustBanner(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp)
                        .padding(bottom = 8.dp),
                )
            }
        },
        bottomBar = {
            StickyBottomBar(
                summary = summary,
                isProcessing = isProcessing,
                verifyPixelsEnabled = preferences.verifyPixelsEnabled,
                hasItems = items.isNotEmpty(),
                onToggleVerifyPixels = onToggleVerifyPixels,
                onCleanAll = onCleanAll,
                onCleanAndShare = onCleanAndShare,
                onClearQueue = onClearQueue,
            )
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .padding(horizontal = 16.dp),
        ) {
            OutputDestinationCard(
                preferences = preferences,
                onChangeFolder = onChangeOutputFolder,
                onResetToGallery = onResetOutputFolder,
                onOpenOutput = onOpenOutputFolder,
            )

            Spacer(modifier = Modifier.height(10.dp))

            if (items.isEmpty()) {
                EmptyQueueState(
                    onSelectPhotos = onSelectPhotos,
                    onSelectFiles = onSelectFiles,
                    onSelectFolder = onSelectFolder,
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                )
            } else {
                // Compact toolbar actions when queue is populated
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedButton(
                        onClick = onSelectPhotos,
                        enabled = !isProcessing,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) {
                        Icon(
                            Icons.Default.AddPhotoAlternate,
                            contentDescription = null,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Text("Photos")
                    }
                    OutlinedButton(
                        onClick = onSelectFiles,
                        enabled = !isProcessing,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) {
                        Icon(
                            Icons.AutoMirrored.Filled.InsertDriveFile,
                            contentDescription = null,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Text("Files")
                    }
                    OutlinedButton(
                        onClick = onSelectFolder,
                        enabled = !isProcessing,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) {
                        Icon(
                            Icons.Default.CreateNewFolder,
                            contentDescription = null,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Text("Folder")
                    }
                }

                // Batch summary chip when items are cleaned
                if (summary.cleanedCount > 0) {
                    BatchSummaryBanner(
                        summary = summary,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 8.dp),
                    )
                }

                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    contentPadding = PaddingValues(bottom = 12.dp),
                ) {
                    items(items, key = { it.id }) { item ->
                        MediaQueueCard(
                            item = item,
                            canRemove = !isProcessing,
                            onClick = { onInspectItem(item) },
                            onRemove = { onRemoveItem(item.id) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun TrustBanner(modifier: Modifier = Modifier) {
    val semantic = ScrubberTheme.semantic
    Surface(
        color = semantic.verifiedContainer,
        shape = RoundedCornerShape(10.dp),
        modifier = modifier,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(
                imageVector = Icons.Default.Shield,
                contentDescription = null,
                tint = semantic.verifiedContent,
                modifier = Modifier.size(16.dp),
            )
            Text(
                text = "Offline · Zero Permissions · Originals Untouched",
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.SemiBold,
                color = semantic.verifiedContent,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun OutputDestinationCard(
    preferences: UserPreferences,
    onChangeFolder: () -> Unit,
    onResetToGallery: () -> Unit,
    onOpenOutput: () -> Unit,
) {
    Card(
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.surfaceVariant,
        ),
        shape = RoundedCornerShape(14.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        imageVector = Icons.Default.FolderOpen,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(20.dp),
                    )
                    Column {
                        Text(
                            text = "Output Destination (New Copies)",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(
                            text = if (preferences.outputMode == OutputMode.MEDIA_STORE_GALLERY) {
                                "Gallery Album: ${preferences.defaultGalleryRelativePath}"
                            } else {
                                "Folder: ${UiFormatters.formatFolderLabel(preferences.customSafTreeUri)}"
                            },
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }

            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TextButton(
                    onClick = onChangeFolder,
                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                ) {
                    Text("Change Folder")
                }
                if (preferences.outputMode == OutputMode.CUSTOM_SAF_FOLDER) {
                    TextButton(
                        onClick = onResetToGallery,
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                    ) {
                        Icon(
                            Icons.Default.Restore,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(4.dp))
                        Text("Reset to Gallery Album")
                    }
                } else {
                    TextButton(
                        onClick = onOpenOutput,
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                    ) {
                        Text("Open")
                    }
                }
            }
        }
    }
}

@Composable
private fun EmptyQueueState(
    onSelectPhotos: () -> Unit,
    onSelectFiles: () -> Unit,
    onSelectFolder: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier.padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Surface(
            color = MaterialTheme.colorScheme.primaryContainer,
            shape = RoundedCornerShape(20.dp),
            modifier = Modifier.size(72.dp),
        ) {
            Box(contentAlignment = Alignment.Center) {
                Icon(
                    imageVector = Icons.Default.AddPhotoAlternate,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onPrimaryContainer,
                    modifier = Modifier.size(36.dp),
                )
            }
        }

        Spacer(modifier = Modifier.height(16.dp))

        Text(
            text = "Losslessly strip C2PA, AI tags & EXIF",
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(6.dp))
        Text(
            text = "Select JPEGs to inspect hidden metadata and save clean, bit-exact copies without re-encoding.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )

        Spacer(modifier = Modifier.height(22.dp))

        Button(
            onClick = onSelectPhotos,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Icon(Icons.Default.AddPhotoAlternate, contentDescription = null)
            Spacer(modifier = Modifier.width(8.dp))
            Text("Select Photos")
        }

        Spacer(modifier = Modifier.height(10.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            OutlinedButton(
                onClick = onSelectFiles,
                modifier = Modifier.weight(1f),
            ) {
                Icon(Icons.AutoMirrored.Filled.InsertDriveFile, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(modifier = Modifier.width(6.dp))
                Text("Select Files")
            }
            OutlinedButton(
                onClick = onSelectFolder,
                modifier = Modifier.weight(1f),
            ) {
                Icon(Icons.Default.CreateNewFolder, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(modifier = Modifier.width(6.dp))
                Text("Select Folder")
            }
        }
    }
}

@Composable
private fun BatchSummaryBanner(
    summary: BatchSummary,
    modifier: Modifier = Modifier,
) {
    val semantic = ScrubberTheme.semantic
    Surface(
        color = semantic.verifiedContainer,
        shape = RoundedCornerShape(10.dp),
        modifier = modifier,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Icon(
                    Icons.Default.CheckCircle,
                    contentDescription = null,
                    tint = semantic.verifiedContent,
                    modifier = Modifier.size(16.dp),
                )
                Text(
                    text = if (summary.allPixelsVerified) {
                        "Cleaned ${summary.cleanedCount}/${summary.totalCount} · Pixels Verified ✓"
                    } else {
                        "Cleaned ${summary.cleanedCount}/${summary.totalCount}"
                    },
                    style = MaterialTheme.typography.labelMedium,
                    fontWeight = FontWeight.SemiBold,
                    color = semantic.verifiedContent,
                )
            }
            Text(
                text = "-${UiFormatters.formatBytes(summary.totalBytesRemoved)}",
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.Bold,
                color = semantic.verifiedContent,
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MediaQueueCard(
    item: MediaItem,
    canRemove: Boolean,
    onClick: () -> Unit,
    onRemove: () -> Unit,
) {
    val inspection: FfiInspectionReport? = when (val state = item.state) {
        is ScrubItemState.Ready -> state.report
        is ScrubItemState.Cleaning -> state.report
        is ScrubItemState.Cleaned -> state.inspection
        is ScrubItemState.Failed -> state.inspection
        ScrubItemState.Inspecting -> null
    }

    Card(
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
        elevation = CardDefaults.cardElevation(defaultElevation = 1.dp),
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(12.dp),
            verticalAlignment = Alignment.Top,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            UriThumbnail(
                uriString = item.sourceUri,
                modifier = Modifier
                    .size(60.dp)
                    .clip(RoundedCornerShape(10.dp)),
            )

            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = item.displayName,
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    if (canRemove) {
                        IconButton(
                            onClick = onRemove,
                            modifier = Modifier.size(28.dp),
                        ) {
                            Icon(
                                Icons.Default.Close,
                                contentDescription = "Remove ${item.displayName}",
                                modifier = Modifier.size(16.dp),
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }

                // Dimensions & removable bytes
                val metaParts = buildList {
                    inspection?.let { report ->
                        UiFormatters.formatDimensions(report.width, report.height)?.let { add(it) }
                    }
                    add(UiFormatters.formatBytes(item.sizeBytes))
                    when (val s = item.state) {
                        is ScrubItemState.Ready -> {
                            add("-${UiFormatters.formatBytes(s.report.estimatedRemovableBytes.toLong())}")
                        }
                        is ScrubItemState.Cleaned -> {
                            add("-${UiFormatters.formatBytes(s.report.bytesRemoved.toLong())} removed")
                        }
                        else -> Unit
                    }
                }
                Text(
                    text = metaParts.joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )

                // Colored metadata & preserved quality pills
                if (inspection != null) {
                    val semantic = ScrubberTheme.semantic
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                        verticalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        if (inspection.hasC2pa) {
                            InspectorBadge("C2PA", semantic.dangerContainer, semantic.dangerContent)
                        }
                        if (inspection.hasAiSourceTag) {
                            InspectorBadge("AI Tag", semantic.dangerContainer, semantic.dangerContent)
                        }
                        if (inspection.hasPhotoshopIrb) {
                            InspectorBadge("Photoshop 8BIM", semantic.warningContainer, semantic.warningContent)
                        }
                        if (inspection.hasDucky) {
                            InspectorBadge("Ducky", semantic.warningContainer, semantic.warningContent)
                        }
                        if (inspection.hasExif || inspection.hasXmp) {
                            val label = when {
                                inspection.hasExif && inspection.hasXmp -> "EXIF/XMP"
                                inspection.hasExif -> "EXIF"
                                else -> "XMP"
                            }
                            InspectorBadge(label, semantic.neutralContainer, semantic.neutralContent)
                        }
                        if (inspection.hasIccProfile) {
                            InspectorBadge("ICC Color", semantic.infoContainer, semantic.infoContent)
                        }
                        if (inspection.hasAdobeApp14) {
                            InspectorBadge("CMYK/Adobe", semantic.infoContainer, semantic.infoContent)
                        }
                        if (inspection.jfifXDpi != null && inspection.jfifYDpi != null) {
                            InspectorBadge("DPI", semantic.infoContainer, semantic.infoContent)
                        }
                    }
                }

                // Live status line
                StatusLine(state = item.state)
            }
        }
    }
}

@Composable
private fun StatusLine(state: ScrubItemState) {
    val semantic = ScrubberTheme.semantic
    when (state) {
        ScrubItemState.Inspecting -> {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                CircularProgressIndicator(modifier = Modifier.size(12.dp), strokeWidth = 2.dp)
                Text(
                    text = "Inspecting markers…",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        is ScrubItemState.Ready -> {
            Text(
                text = "Ready · Tap to inspect segments",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.primary,
                fontWeight = FontWeight.Medium,
            )
        }
        is ScrubItemState.Cleaning -> {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                CircularProgressIndicator(modifier = Modifier.size(12.dp), strokeWidth = 2.dp)
                Text(
                    text = "Cleaning…",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.primary,
                    fontWeight = FontWeight.Medium,
                )
            }
        }
        is ScrubItemState.Cleaned -> {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Icon(
                        Icons.Default.CheckCircle,
                        contentDescription = null,
                        tint = semantic.verifiedContent,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = if (state.verification?.identical == true) {
                            "Cleaned · Pixels Verified ✓"
                        } else {
                            "Cleaned"
                        },
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.SemiBold,
                        color = semantic.verifiedContent,
                    )
                }
                Text(
                    text = "Saved → ${state.outputDisplayPath}",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        is ScrubItemState.Failed -> {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Icon(
                    Icons.Default.ErrorOutline,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.error,
                    modifier = Modifier.size(14.dp),
                )
                Text(
                    text = state.message,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.error,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun StickyBottomBar(
    summary: BatchSummary,
    isProcessing: Boolean,
    verifyPixelsEnabled: Boolean,
    hasItems: Boolean,
    onToggleVerifyPixels: (Boolean) -> Unit,
    onCleanAll: () -> Unit,
    onCleanAndShare: () -> Unit,
    onClearQueue: () -> Unit,
) {
    Surface(
        tonalElevation = 3.dp,
        shadowElevation = 6.dp,
        color = MaterialTheme.colorScheme.surface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (isProcessing) {
                val progress = if (summary.totalCount > 0) {
                    (summary.cleanedCount + summary.failedCount).toFloat() / summary.totalCount.toFloat()
                } else {
                    0f
                }
                LinearProgressIndicator(
                    progress = { progress.coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "Verify Bit-Exact Pixels (SHA-256)",
                    style = MaterialTheme.typography.bodySmall,
                    fontWeight = FontWeight.Medium,
                )
                Switch(
                    checked = verifyPixelsEnabled,
                    onCheckedChange = onToggleVerifyPixels,
                    enabled = !isProcessing,
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    onClick = onCleanAll,
                    enabled = !isProcessing && summary.readyCount > 0,
                    modifier = Modifier.weight(1.2f),
                ) {
                    Icon(
                        Icons.Default.CleaningServices,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(
                        text = if (summary.readyCount > 0) {
                            "Clean All (${summary.readyCount})"
                        } else {
                            "Clean All"
                        },
                        maxLines = 1,
                    )
                }

                OutlinedButton(
                    onClick = onCleanAndShare,
                    enabled = !isProcessing && summary.readyCount > 0,
                    modifier = Modifier.weight(1f),
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                ) {
                    Icon(
                        Icons.Default.Share,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text("Clean & Share", maxLines = 1)
                }

                IconButton(
                    onClick = onClearQueue,
                    enabled = !isProcessing && hasItems,
                ) {
                    Icon(
                        Icons.Default.DeleteSweep,
                        contentDescription = "Clear Queue",
                    )
                }
            }
        }
    }
}

@Composable
private fun UriThumbnail(
    uriString: String,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    var bitmap by remember(uriString) { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(uriString) {
        bitmap = withContext(Dispatchers.IO) {
            decodeDownsampledThumbnail(context, Uri.parse(uriString), targetPx = 180)
        }
    }

    Box(
        modifier = modifier.background(MaterialTheme.colorScheme.surfaceVariant),
        contentAlignment = Alignment.Center,
    ) {
        val loaded = bitmap
        if (loaded != null) {
            Image(
                bitmap = loaded.asImageBitmap(),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Icon(
                imageVector = Icons.Default.Image,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(24.dp),
            )
        }
    }
}

private fun decodeDownsampledThumbnail(
    context: Context,
    uri: Uri,
    targetPx: Int,
): Bitmap? = runCatching {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    context.contentResolver.openInputStream(uri)?.use { stream ->
        BitmapFactory.decodeStream(stream, null, bounds)
    } ?: return null

    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null

    var sampleSize = 1
    while (bounds.outWidth / (sampleSize * 2) >= targetPx &&
        bounds.outHeight / (sampleSize * 2) >= targetPx
    ) {
        sampleSize *= 2
    }

    val decodeOpts = BitmapFactory.Options().apply { inSampleSize = sampleSize }
    context.contentResolver.openInputStream(uri)?.use { stream ->
        BitmapFactory.decodeStream(stream, null, decodeOpts)
    }
}.getOrNull()
