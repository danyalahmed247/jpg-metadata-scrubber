package app.jpgscrubber.ui

import uniffi.scrubber_ffi.FfiInspectionReport
import java.util.Locale

/**
 * Pure formatting helpers used across Compose screens and bottom sheets.
 */
object UiFormatters {

    fun formatBytes(bytes: Long): String {
        val value = bytes.coerceAtLeast(0L)
        return when {
            value < 1_024L -> "$value B"
            value < 1_024L * 1_024L -> {
                val kb = value / 1_024.0
                if (kb >= 100.0) String.format(Locale.US, "%.0f KB", kb)
                else String.format(Locale.US, "%.1f KB", kb)
            }
            else -> String.format(Locale.US, "%.2f MB", value / (1_024.0 * 1_024.0))
        }
    }

    fun formatDimensions(width: UShort?, height: UShort?): String? {
        if (width == null || height == null) return null
        return "${width} × ${height}"
    }

    fun formatOrientation(orientation: UShort?): String = when (orientation?.toInt()) {
        null -> "None"
        1 -> "Normal (1)"
        2 -> "Flip Horizontal (2)"
        3 -> "Rotate 180° (3)"
        4 -> "Flip Vertical (4)"
        5 -> "Transpose (5)"
        6 -> "Rotate 90° CW (6)"
        7 -> "Transverse (7)"
        8 -> "Rotate 270° CW (8)"
        else -> "Unknown ($orientation)"
    }

    fun formatAdobeTransform(transform: UByte?): String = when (transform?.toInt()) {
        0 -> "Unknown / CMYK (0)"
        1 -> "YCbCr (1)"
        2 -> "YCCK (2)"
        else -> transform?.toString() ?: "Present"
    }

    /**
     * Compact list of removed metadata categories for Share-Sheet and summary banners.
     */
    fun summarizeRemovedCategories(report: FfiInspectionReport?): String {
        if (report == null) return "metadata"
        val parts = mutableListOf<String>()
        if (report.hasC2pa) parts += "C2PA"
        if (report.hasAiSourceTag) parts += "AI Tag"
        if (report.hasPhotoshopIrb) parts += "Photoshop 8BIM"
        if (report.hasDucky) parts += "Ducky"
        if (report.hasExif) parts += "EXIF"
        if (report.hasXmp) parts += "XMP"
        if (report.trailingBytesAfterEoi > 0u) parts += "Trailing Bytes"
        return if (parts.isEmpty()) "non-essential metadata" else parts.joinToString(" + ")
    }

    fun formatFolderLabel(treeUri: String?): String {
        if (treeUri.isNullOrBlank()) return "Selected SAF Folder"
        val decoded = android.net.Uri.decode(treeUri)
        val afterColon = decoded.substringAfterLast(':', decoded)
        return afterColon.substringAfterLast('/').ifBlank { "Selected SAF Folder" }
    }
}
