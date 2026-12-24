package app.jpgscrubber.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.SaveAlt
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.jpgscrubber.ui.theme.ScrubberTheme

/**
 * UI state for the translucent OS Share-Sheet scrub overlay.
 */
sealed interface ShareScrubUiState {
    data class Processing(val count: Int) : ShareScrubUiState

    data class Ready(
        val fileCount: Int,
        val summaryLine: String,
        val pixelsVerified: Boolean,
        val failedCount: Int,
        val savedMessage: String? = null,
        val isSaving: Boolean = false,
    ) : ShareScrubUiState

    data class Error(val message: String) : ShareScrubUiState
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShareScrubSheet(
    state: ShareScrubUiState,
    onShareCleanCopy: () -> Unit,
    onSaveToGallery: () -> Unit,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Default.Shield,
                        contentDescription = null,
                        tint = ScrubberTheme.semantic.verifiedContent,
                    )
                    Text(
                        text = "JPG Scrubber",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                    )
                }
                IconButton(onClick = onDismiss) {
                    Icon(Icons.Default.Close, contentDescription = "Close")
                }
            }

            when (state) {
                is ShareScrubUiState.Processing -> {
                    Surface(
                        color = MaterialTheme.colorScheme.surfaceVariant,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            modifier = Modifier.padding(16.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            CircularProgressIndicator(modifier = Modifier.size(22.dp), strokeWidth = 2.5.dp)
                            Text(
                                text = if (state.count == 1) {
                                    "Scrubbing metadata in memory…"
                                } else {
                                    "Scrubbing ${state.count} images in memory…"
                                },
                                style = MaterialTheme.typography.bodyMedium,
                            )
                        }
                    }
                }

                is ShareScrubUiState.Ready -> {
                    val semantic = ScrubberTheme.semantic
                    Surface(
                        color = semantic.verifiedContainer,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column(
                            modifier = Modifier.padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Icon(
                                    Icons.Default.CheckCircle,
                                    contentDescription = null,
                                    tint = semantic.verifiedContent,
                                    modifier = Modifier.size(18.dp),
                                )
                                Text(
                                    text = if (state.fileCount == 1) {
                                        "Ready · 1 clean copy prepared"
                                    } else {
                                        "Ready · ${state.fileCount} clean copies prepared"
                                    },
                                    style = MaterialTheme.typography.labelLarge,
                                    fontWeight = FontWeight.SemiBold,
                                    color = semantic.verifiedContent,
                                )
                            }
                            Text(
                                text = state.summaryLine,
                                style = MaterialTheme.typography.bodySmall,
                                color = semantic.verifiedContent,
                            )
                            if (state.failedCount > 0) {
                                Text(
                                    text = "${state.failedCount} item(s) could not be scrubbed (non-JPEG or unreadable).",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = semantic.dangerContent,
                                )
                            }
                        }
                    }

                    state.savedMessage?.let { msg ->
                        Text(
                            text = msg,
                            style = MaterialTheme.typography.bodySmall,
                            fontWeight = FontWeight.Medium,
                            color = semantic.verifiedContent,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }

                    Button(
                        onClick = onShareCleanCopy,
                        enabled = !state.isSaving,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Icon(Icons.Default.Share, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Share Clean Copy...")
                    }

                    OutlinedButton(
                        onClick = onSaveToGallery,
                        enabled = !state.isSaving,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        if (state.isSaving) {
                            CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                        } else {
                            Icon(Icons.Default.SaveAlt, contentDescription = null, modifier = Modifier.size(18.dp))
                        }
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Save to Pictures/JPGScrubber")
                    }
                }

                is ShareScrubUiState.Error -> {
                    val semantic = ScrubberTheme.semantic
                    Surface(
                        color = semantic.dangerContainer,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            modifier = Modifier.padding(14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Icon(
                                Icons.Default.ErrorOutline,
                                contentDescription = null,
                                tint = semantic.dangerContent,
                            )
                            Text(
                                text = state.message,
                                style = MaterialTheme.typography.bodyMedium,
                                color = semantic.dangerContent,
                            )
                        }
                    }
                    OutlinedButton(
                        onClick = onDismiss,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text("Close")
                    }
                }
            }

            Spacer(modifier = Modifier.height(4.dp))
        }
    }
}
