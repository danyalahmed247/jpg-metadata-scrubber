package app.jpgscrubber.storage

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.provider.MediaStore
import java.io.IOException

/**
 * Result returned after writing a brand-new cleaned file.
 */
data class SavedOutputResult(
    val uri: Uri,
    val displayPath: String,
)

/**
 * Non-destructive writer that inserts brand-new entries into `MediaStore`
 * under `Pictures/JPGScrubber` (or optional relative subfolder) using
 * `IS_PENDING = 1 -> 0`.
 *
 * INVARIANT: Never queries, updates, or overwrites any existing `MediaStore` row.
 */
class MediaStoreOutputWriter(private val context: Context) {

    fun writeNewJpeg(
        cleanedBytes: ByteArray,
        displayName: String,
        baseRelativePath: String = OutputPreferences.DEFAULT_GALLERY_RELATIVE_PATH,
        relativeSubdir: String? = null,
    ): SavedOutputResult {
        val resolver = context.contentResolver
        val normalizedBase = baseRelativePath.trim().trim('/')
        val normalizedSubdir = relativeSubdir
            ?.split('/')
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() && it != "." && it != ".." }
            ?.joinToString("/")
            .orEmpty()

        val relativePath = if (normalizedSubdir.isNotEmpty()) {
            "$normalizedBase/$normalizedSubdir"
        } else {
            normalizedBase
        }

        val safeDisplayName = displayName.trim().ifEmpty { "cleaned.jpg" }
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, safeDisplayName)
            put(MediaStore.Images.Media.MIME_TYPE, "image/jpeg")
            put(MediaStore.Images.Media.RELATIVE_PATH, relativePath)
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }

        val newUri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
            ?: throw IOException("Failed to create MediaStore entry for $safeDisplayName")

        try {
            val outStream = resolver.openOutputStream(newUri)
                ?: throw IOException("Failed to open output stream for $newUri")
            outStream.use { stream ->
                stream.write(cleanedBytes)
                stream.flush()
            }

            val publishValues = ContentValues().apply {
                put(MediaStore.Images.Media.IS_PENDING, 0)
            }
            resolver.update(newUri, publishValues, null, null)

            return SavedOutputResult(
                uri = newUri,
                displayPath = "$relativePath/$safeDisplayName",
            )
        } catch (t: Throwable) {
            runCatching { resolver.delete(newUri, null, null) }
            throw t
        }
    }
}

