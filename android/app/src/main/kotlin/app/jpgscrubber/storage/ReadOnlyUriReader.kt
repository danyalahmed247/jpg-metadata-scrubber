package app.jpgscrubber.storage

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.documentfile.provider.DocumentFile
import java.io.IOException

/**
 * Metadata resolved from a read-only input [Uri].
 */
data class ResolvedInputFile(
    val uri: Uri,
    val displayName: String,
    val sizeBytes: Long,
    val relativeSubdir: String? = null,
)

/**
 * Strictly read-only input reader backed by `ContentResolver.openInputStream`.
 *
 * INVARIANT: Never opens an input `Uri` with write modes (`"w"`, `"rw"`, `"wt"`),
 * and never mutates or deletes any source document.
 */
class ReadOnlyUriReader(private val context: Context) {

    private val resolver: ContentResolver get() = context.contentResolver

    /**
     * Reads all raw bytes from [uri] strictly in read-only mode.
     */
    fun readAllBytes(uri: Uri): ByteArray {
        val stream = resolver.openInputStream(uri)
            ?: throw IOException("Unable to open read-only stream for $uri")
        return stream.use { it.readBytes() }
    }

    /**
     * Resolves display name and byte size via [OpenableColumns] without modifying the source.
     */
    fun resolveMetadata(uri: Uri, relativeSubdir: String? = null): ResolvedInputFile {
        var displayName: String? = null
        var sizeBytes: Long = -1L

        runCatching {
            resolver.query(
                uri,
                arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE),
                null,
                null,
                null,
            )?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val nameIdx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (nameIdx >= 0 && !cursor.isNull(nameIdx)) {
                        displayName = cursor.getString(nameIdx)
                    }
                    val sizeIdx = cursor.getColumnIndex(OpenableColumns.SIZE)
                    if (sizeIdx >= 0 && !cursor.isNull(sizeIdx)) {
                        sizeBytes = cursor.getLong(sizeIdx)
                    }
                }
            }
        }

        val safeName = displayName?.takeIf { it.isNotBlank() }
            ?: uri.lastPathSegment?.substringAfterLast('/')?.takeIf { it.isNotBlank() }
            ?: "image.jpg"

        return ResolvedInputFile(
            uri = uri,
            displayName = safeName,
            sizeBytes = sizeBytes.coerceAtLeast(0L),
            relativeSubdir = relativeSubdir,
        )
    }

    /**
     * Recursively discovers JPEG files inside a SAF directory tree [treeUri].
     * Automatically skips [excludeTreeUri] (e.g., the user's configured output folder)
     * so previously cleaned outputs are never re-queued.
     */
    fun discoverJpegsInTree(
        treeUri: Uri,
        excludeTreeUri: Uri? = null,
    ): List<ResolvedInputFile> {
        val root = DocumentFile.fromTreeUri(context, treeUri) ?: return emptyList()
        val excludedDocId = excludeTreeUri?.let {
            runCatching { DocumentsContract.getTreeDocumentId(it) }.getOrNull()
        }

        val results = mutableListOf<ResolvedInputFile>()
        walkDirectory(
            dir = root,
            currentSubdir = "",
            excludedTreeUri = excludeTreeUri,
            excludedDocId = excludedDocId,
            out = results,
        )
        return results
    }

    private fun walkDirectory(
        dir: DocumentFile,
        currentSubdir: String,
        excludedTreeUri: Uri?,
        excludedDocId: String?,
        out: MutableList<ResolvedInputFile>,
    ) {
        if (excludedTreeUri != null && dir.uri == excludedTreeUri) return
        if (excludedDocId != null) {
            val dirDocId = runCatching { DocumentsContract.getDocumentId(dir.uri) }.getOrNull()
            if (dirDocId == excludedDocId) return
        }

        val children = runCatching { dir.listFiles() }.getOrNull() ?: return
        for (child in children) {
            val name = child.name ?: continue
            if (child.isDirectory) {
                val nextSubdir = if (currentSubdir.isEmpty()) name else "$currentSubdir/$name"
                walkDirectory(child, nextSubdir, excludedTreeUri, excludedDocId, out)
            } else if (child.isFile && isJpegCandidate(name, child.type)) {
                out += ResolvedInputFile(
                    uri = child.uri,
                    displayName = name,
                    sizeBytes = child.length().coerceAtLeast(0L),
                    relativeSubdir = currentSubdir.ifEmpty { null },
                )
            }
        }
    }

    private fun isJpegCandidate(name: String, mimeType: String?): Boolean {
        if (mimeType.equals("image/jpeg", ignoreCase = true)) return true
        val lower = name.lowercase()
        return lower.endsWith(".jpg") || lower.endsWith(".jpeg")
    }
}

