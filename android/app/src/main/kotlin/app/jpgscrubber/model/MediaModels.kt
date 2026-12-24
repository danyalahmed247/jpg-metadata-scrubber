package app.jpgscrubber.model

import uniffi.scrubber_ffi.FfiCleanReport
import uniffi.scrubber_ffi.FfiInspectionReport
import uniffi.scrubber_ffi.FfiPixelVerification
import uniffi.scrubber_ffi.MediaFormat

/**
 * Non-destructive output destination modes for scrubbed media.
 */
enum class OutputMode {
    /** Default: insert brand-new entries into MediaStore `Pictures/JPGScrubber`. */
    MEDIA_STORE_GALLERY,

    /** Write collision-suffixed new files into a user-selected SAF folder tree. */
    CUSTOM_SAF_FOLDER,
}

/**
 * Lifecycle state for an individual queued media item.
 */
sealed interface ScrubItemState {
    data object Inspecting : ScrubItemState
    data class Ready(val report: FfiInspectionReport) : ScrubItemState
    data class Cleaning(val report: FfiInspectionReport?) : ScrubItemState
    data class Cleaned(
        val inspection: FfiInspectionReport?,
        val report: FfiCleanReport,
        val verification: FfiPixelVerification?,
        val outputUri: String?,
        val outputDisplayPath: String,
    ) : ScrubItemState
    data class Failed(
        val message: String,
        val inspection: FfiInspectionReport? = null,
    ) : ScrubItemState
}

/**
 * Format-aware representation of a queued media item.
 */
data class MediaItem(
    val id: String,
    val sourceUri: String,
    val displayName: String,
    val sizeBytes: Long,
    val relativeSubdir: String? = null,
    val format: MediaFormat? = null,
    val state: ScrubItemState = ScrubItemState.Inspecting,
) {
    val estimatedMegapixels: Double?
        get() {
            val report = when (val s = state) {
                is ScrubItemState.Ready -> s.report
                is ScrubItemState.Cleaning -> s.report
                is ScrubItemState.Cleaned -> s.inspection
                is ScrubItemState.Failed -> s.inspection
                ScrubItemState.Inspecting -> null
            } ?: return null
            val w = report.width?.toLong() ?: return null
            val h = report.height?.toLong() ?: return null
            return (w * h) / 1_000_000.0
        }
}

/**
 * Aggregate progress & result summary across the active batch queue.
 */
data class BatchSummary(
    val totalCount: Int = 0,
    val readyCount: Int = 0,
    val cleaningCount: Int = 0,
    val cleanedCount: Int = 0,
    val failedCount: Int = 0,
    val totalBytesRemoved: Long = 0L,
    val allPixelsVerified: Boolean = false,
)

/**
 * Pure utility resolving collision-safe filenames (`photo.jpg` -> `photo_1.jpg` -> `photo_2.jpg`).
 * Keeps matching semantics with desktop `scrubber-core` non-destructive naming.
 */
fun resolveUniqueFileName(existingNames: Set<String>, desiredName: String): String {
    val sanitized = desiredName.trim().ifEmpty { "cleaned.jpg" }
    if (sanitized !in existingNames) return sanitized

    val dotIndex = sanitized.lastIndexOf('.')
    val (stem, ext) = if (dotIndex > 0) {
        sanitized.substring(0, dotIndex) to sanitized.substring(dotIndex)
    } else {
        sanitized to ""
    }

    var counter = 1
    while (true) {
        val candidate = "${stem}_${counter}${ext}"
        if (candidate !in existingNames) return candidate
        counter++
    }
}

/**
 * Deterministic SemVer -> Android `versionCode` helper matching `scripts/bump_version.sh`.
 * Formula: MAJOR * 1_000_000 + MINOR * 10_000 + PATCH * 100 + STAGE
 */
fun computeVersionCode(semver: String): Int {
    val regex = Regex("""^(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta|rc)\.(\d+))?$""")
    val match = regex.matchEntire(semver)
        ?: throw IllegalArgumentException("Invalid SemVer: '$semver'")

    val major = match.groupValues[1].toInt()
    val minor = match.groupValues[2].toInt()
    val patch = match.groupValues[3].toInt()
    val preKind = match.groupValues[4]
    val preNum = match.groupValues[5].takeIf { it.isNotEmpty() }?.toInt()

    require(minor in 0..99 && patch in 0..99) {
        "MINOR and PATCH must be 0..99 (got $minor.$patch)"
    }

    val stage = when (preKind) {
        "" -> 99
        "alpha" -> {
            require(preNum != null && preNum in 1..49) { "alpha.N must be 1..49" }
            preNum
        }
        "beta" -> {
            require(preNum != null && preNum in 1..29) { "beta.N must be 1..29" }
            50 + preNum
        }
        "rc" -> {
            require(preNum != null && preNum in 1..18) { "rc.N must be 1..18" }
            80 + preNum
        }
        else -> error("Unexpected prerelease tag: $preKind")
    }

    return (major * 1_000_000) + (minor * 10_000) + (patch * 100) + stage
}

