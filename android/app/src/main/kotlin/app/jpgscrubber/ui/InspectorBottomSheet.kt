package app.jpgscrubber.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Security
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.jpgscrubber.model.MediaItem
import app.jpgscrubber.model.ScrubItemState
import app.jpgscrubber.ui.theme.ScrubberTheme
import uniffi.scrubber_ffi.FfiInspectionReport
import uniffi.scrubber_ffi.FfiMarkerInfo
import uniffi.scrubber_ffi.FfiPlannedAction

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun InspectorBottomSheet(
    item: MediaItem,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val inspection: FfiInspectionReport? = when (val state = item.state) {
        is ScrubItemState.Ready -> state.report
        is ScrubItemState.Cleaning -> state.report
        is ScrubItemState.Cleaned -> state.inspection
        is ScrubItemState.Failed -> state.inspection
        ScrubItemState.Inspecting -> null
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .padding(bottom = 24.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = item.displayName,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val subtitleParts = buildList {
                        add(UiFormatters.formatBytes(item.sizeBytes))
                        inspection?.let { report ->
                            UiFormatters.formatDimensions(report.width, report.height)?.let { add(it) }
                            if (report.isProgressive) add("Progressive")
                        }
                    }
                    Text(
                        text = subtitleParts.joinToString(" · "),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                IconButton(onClick = onDismiss) {
                    Icon(Icons.Default.Close, contentDescription = "Close inspector")
                }
            }

            Spacer(modifier = Modifier.height(12.dp))

            if (inspection == null) {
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
                        Icon(
                            Icons.Default.Info,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(
                            text = when (val s = item.state) {
                                ScrubItemState.Inspecting -> "Inspecting JPEG markers…"
                                is ScrubItemState.Failed -> "Inspection failed: ${s.message}"
                                else -> "No segment details available."
                            },
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                }
                return@ModalBottomSheet
            }

            LazyColumn(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                // Verification banner if already cleaned
                if (item.state is ScrubItemState.Cleaned) {
                    item {
                        val cleaned = item.state
                        val semantic = ScrubberTheme.semantic
                        Surface(
                            color = semantic.verifiedContainer,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column(modifier = Modifier.padding(14.dp)) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    Icon(
                                        Icons.Default.CheckCircle,
                                        contentDescription = null,
                                        tint = semantic.verifiedContent,
                                    )
                                    Text(
                                        text = if (cleaned.verification?.identical == true) {
                                            "Cleaned · Pixels Verified Bit-Exact ✓"
                                        } else {
                                            "Cleaned Losslessly"
                                        },
                                        style = MaterialTheme.typography.labelLarge,
                                        fontWeight = FontWeight.SemiBold,
                                        color = semantic.verifiedContent,
                                    )
                                }
                                Spacer(modifier = Modifier.height(4.dp))
                                Text(
                                    text = "Removed ${UiFormatters.formatBytes(cleaned.report.bytesRemoved.toLong())} · Saved to ${cleaned.outputDisplayPath}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = semantic.verifiedContent,
                                )
                                cleaned.verification?.let { v ->
                                    Spacer(modifier = Modifier.height(4.dp))
                                    Text(
                                        text = "SHA-256: ${v.sha256After.take(24)}…",
                                        style = MaterialTheme.typography.labelSmall.copy(
                                            fontFamily = FontFamily.Monospace,
                                        ),
                                        color = semantic.verifiedContent.copy(alpha = 0.85f),
                                    )
                                }
                            }
                        }
                    }
                }

                // Summary details card
                item {
                    Surface(
                        color = MaterialTheme.colorScheme.surfaceVariant,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column(
                            modifier = Modifier.padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = "Metadata & Quality Summary",
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.SemiBold,
                            )
                            DetailRow(
                                label = "Estimated Removable",
                                value = "-${UiFormatters.formatBytes(inspection.estimatedRemovableBytes.toLong())}",
                                valueColor = if (inspection.estimatedRemovableBytes > 0u) {
                                    ScrubberTheme.semantic.dangerContent
                                } else {
                                    ScrubberTheme.semantic.verifiedContent
                                },
                            )
                            DetailRow(
                                label = "EXIF Orientation",
                                value = UiFormatters.formatOrientation(inspection.exifOrientation),
                            )
                            DetailRow(
                                label = "ICC Color Profile",
                                value = if (inspection.hasIccProfile) {
                                    "Preserved (${UiFormatters.formatBytes(inspection.iccBytes.toLong())})"
                                } else {
                                    "None"
                                },
                                valueColor = if (inspection.hasIccProfile) {
                                    ScrubberTheme.semantic.verifiedContent
                                } else {
                                    MaterialTheme.colorScheme.onSurface
                                },
                            )
                            DetailRow(
                                label = "Adobe APP14 Color",
                                value = if (inspection.hasAdobeApp14) {
                                    UiFormatters.formatAdobeTransform(inspection.adobeColorTransform)
                                } else {
                                    "None"
                                },
                            )
                            if (inspection.jfifXDpi != null && inspection.jfifYDpi != null) {
                                DetailRow(
                                    label = "JFIF DPI",
                                    value = "${inspection.jfifXDpi} × ${inspection.jfifYDpi} DPI (preserved)",
                                )
                            }
                            if (inspection.trailingBytesAfterEoi > 0u) {
                                DetailRow(
                                    label = "Trailing Bytes (after EOI)",
                                    value = "${UiFormatters.formatBytes(inspection.trailingBytesAfterEoi.toLong())} (stripped)",
                                    valueColor = ScrubberTheme.semantic.warningContent,
                                )
                            }
                        }
                    }
                }

                // C2PA & AI indicators
                if (inspection.hasC2pa || inspection.hasAiSourceTag) {
                    item {
                        val semantic = ScrubberTheme.semantic
                        Surface(
                            color = semantic.dangerContainer,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column(
                                modifier = Modifier.padding(14.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    Icon(
                                        Icons.Default.Warning,
                                        contentDescription = null,
                                        tint = semantic.dangerContent,
                                    )
                                    Text(
                                        text = "C2PA & AI Provenance Indicators",
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.SemiBold,
                                        color = semantic.dangerContent,
                                    )
                                }
                                if (inspection.hasC2pa) {
                                    Text(
                                        text = "${inspection.c2paSegments} C2PA/JUMBF segment(s) · ${UiFormatters.formatBytes(inspection.c2paBytes.toLong())}",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = semantic.dangerContent,
                                    )
                                }
                                inspection.digitalSourceType?.let { dst ->
                                    Text(
                                        text = "DigitalSourceType: $dst",
                                        style = MaterialTheme.typography.bodySmall.copy(
                                            fontFamily = FontFamily.Monospace,
                                        ),
                                        color = semantic.dangerContent,
                                    )
                                }
                                if (inspection.c2paIndicators.isNotEmpty()) {
                                    FlowRow(
                                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                                        verticalArrangement = Arrangement.spacedBy(6.dp),
                                    ) {
                                        inspection.c2paIndicators.forEach { indicator ->
                                            InspectorBadge(
                                                text = indicator,
                                                containerColor = MaterialTheme.colorScheme.surface.copy(alpha = 0.7f),
                                                contentColor = semantic.dangerContent,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Binary JPEG Segments header
                item {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(top = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            Icons.Default.Security,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary,
                        )
                        Text(
                            text = "JPEG Binary Segments (${inspection.segments.size})",
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }

                items(inspection.segments) { segment ->
                    SegmentRow(segment = segment)
                }

                item {
                    Spacer(modifier = Modifier.height(8.dp))
                }
            }
        }
    }
}

@Composable
private fun DetailRow(
    label: String,
    value: String,
    valueColor: Color = MaterialTheme.colorScheme.onSurface,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(modifier = Modifier.width(12.dp))
        Text(
            text = value,
            style = MaterialTheme.typography.bodySmall,
            fontWeight = FontWeight.Medium,
            color = valueColor,
        )
    }
}

@Composable
private fun SegmentRow(segment: FfiMarkerInfo) {
    val semantic = ScrubberTheme.semantic
    val (badgeText, badgeBg, badgeFg) = when (segment.plannedAction) {
        FfiPlannedAction.STRIP -> Triple("STRIP", semantic.dangerContainer, semantic.dangerContent)
        FfiPlannedAction.SANITIZE -> Triple("SANITIZE", semantic.warningContainer, semantic.warningContent)
        FfiPlannedAction.KEEP -> Triple("KEEP", semantic.verifiedContainer, semantic.verifiedContent)
    }

    Column(modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = segment.markerHex,
                        style = MaterialTheme.typography.labelMedium.copy(
                            fontFamily = FontFamily.Monospace,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = MaterialTheme.colorScheme.primary,
                    )
                    Text(
                        text = segment.name,
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Text(
                    text = "${segment.category} · ${UiFormatters.formatBytes(segment.rawBytes.toLong())} · offset ${segment.offset}",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Spacer(modifier = Modifier.width(8.dp))
            InspectorBadge(
                text = badgeText,
                containerColor = badgeBg,
                contentColor = badgeFg,
            )
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
    }
}

@Composable
fun InspectorBadge(
    text: String,
    containerColor: Color,
    contentColor: Color,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(6.dp))
            .background(containerColor)
            .padding(horizontal = 8.dp, vertical = 3.dp),
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.labelSmall,
            fontWeight = FontWeight.SemiBold,
            color = contentColor,
        )
    }
}
