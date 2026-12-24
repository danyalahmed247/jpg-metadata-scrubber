package app.jpgscrubber.storage

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import androidx.documentfile.provider.DocumentFile
import app.jpgscrubber.model.resolveUniqueFileName
import java.io.IOException

/**
 * Non-destructive writer for a user-selected SAF destination folder (`OpenDocumentTree`).
 *
 * INVARIANT: Refuses to alias or overwrite [inputUri], and always resolves filename
 * collisions with `_1`, `_2`, ... suffixes before creating a brand-new `DocumentFile`.
 */
class SafFolderWriter(private val context: Context) {

    fun writeNewJpeg(
        treeUri: Uri,
        inputUri: Uri,
        cleanedBytes: ByteArray,
        desiredName: String,
    ): SavedOutputResult {
        val resolver = context.contentResolver
        val hasWriteGrant = resolver.persistedUriPermissions.any { perm ->
            perm.uri == treeUri && perm.isWritePermission
        }
        if (!hasWriteGrant) {
            throw IOException("Write permission for the selected output folder is no longer active.")
        }

        val rootDir = DocumentFile.fromTreeUri(context, treeUri)
            ?: throw IOException("Selected output folder is inaccessible.")
        if (!rootDir.isDirectory || !rootDir.canWrite()) {
            throw IOException("Selected output folder is not writable.")
        }

        val existingNames = rootDir.listFiles()
            .mapNotNull { it.name }
            .toSet()
        val uniqueName = resolveUniqueFileName(existingNames, desiredName)

        val newFile = rootDir.createFile("image/jpeg", uniqueName)
            ?: throw IOException("Failed to create output file '$uniqueName' in selected folder.")

        if (isSameDocument(newFile.uri, inputUri)) {
            runCatching { newFile.delete() }
            throw IOException("Safety check blocked write because output aliases the input file.")
        }

        try {
            val outStream = resolver.openOutputStream(newFile.uri, "w")
                ?: throw IOException("Failed to open output stream for '$uniqueName'.")
            outStream.use { stream ->
                stream.write(cleanedBytes)
                stream.flush()
            }
            val folderName = rootDir.name ?: "Selected Folder"
            return SavedOutputResult(
                uri = newFile.uri,
                displayPath = "$folderName/$uniqueName",
            )
        } catch (t: Throwable) {
            runCatching { newFile.delete() }
            throw t
        }
    }

    private fun isSameDocument(a: Uri, b: Uri): Boolean {
        if (a == b) return true
        val idA = runCatching { DocumentsContract.getDocumentId(a) }.getOrNull()
        val idB = runCatching { DocumentsContract.getDocumentId(b) }.getOrNull()
        return idA != null && idB != null && a.authority == b.authority && idA == idB
    }
}

