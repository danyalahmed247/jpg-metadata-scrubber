package app.jpgscrubber.storage

import android.content.Context
import android.net.Uri
import androidx.core.content.FileProvider
import app.jpgscrubber.model.resolveUniqueFileName
import java.io.File
import java.io.FileOutputStream

/**
 * Writes cleaned JPEGs to an isolated internal cache directory (`cacheDir/shared_cleaned/`)
 * and returns `FileProvider` `Uri`s for ephemeral outbound sharing.
 */
class ShareCacheWriter(private val context: Context) {

    companion object {
        const val CACHE_SUBDIR = "shared_cleaned"
        private const val MAX_AGE_MS = 24L * 60L * 60L * 1000L // 24 hours
    }

    private val shareDir: File
        get() = File(context.cacheDir, CACHE_SUBDIR).apply {
            if (!exists()) mkdirs()
        }

    /**
     * Deletes ephemeral shared files older than [maxAgeMs] (default 24 hours).
     */
    fun purgeExpired(maxAgeMs: Long = MAX_AGE_MS, nowMs: Long = System.currentTimeMillis()) {
        val dir = File(context.cacheDir, CACHE_SUBDIR)
        if (!dir.exists()) return
        dir.listFiles()?.forEach { file ->
            if (file.isFile && (nowMs - file.lastModified()) > maxAgeMs) {
                runCatching { file.delete() }
            }
        }
    }

    /**
     * Writes [cleanedBytes] into `cacheDir/shared_cleaned/` with a collision-safe filename
     * and returns a `FileProvider` content `Uri`.
     */
    fun writeForSharing(cleanedBytes: ByteArray, desiredName: String): Uri {
        val dir = shareDir
        val existingNames = dir.listFiles()?.map { it.name }?.toSet().orEmpty()
        val uniqueName = resolveUniqueFileName(existingNames, desiredName)
        val outFile = File(dir, uniqueName)

        FileOutputStream(outFile).use { stream ->
            stream.write(cleanedBytes)
            stream.flush()
        }

        val authority = "${context.packageName}.fileprovider"
        return FileProvider.getUriForFile(context, authority, outFile)
    }
}

