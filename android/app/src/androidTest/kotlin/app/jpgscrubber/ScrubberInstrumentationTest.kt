package app.jpgscrubber

import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Color
import android.provider.MediaStore
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.jpgscrubber.bridge.ScrubberNativeBridge
import app.jpgscrubber.storage.MediaStoreOutputWriter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.scrubber_ffi.FfiPlannedAction
import uniffi.scrubber_ffi.MediaFormat
import java.io.ByteArrayOutputStream

@RunWith(AndroidJUnit4::class)
class ScrubberInstrumentationTest {

    @Test
    fun nativeLibraryLoadsAndReportsVersion() {
        val version = ScrubberNativeBridge.engineVersion()
        assertTrue("Expected non-empty engine version", version.isNotBlank())
        assertEquals(BuildConfig.VERSION_NAME, version)
    }

    @Test
    fun scrubsMultiSegmentC2paAndPhotoshopWithBitExactPixels() {
        val baseJpeg = createMinimalJpegBytes()
        val c2paChunk1 = "c2pa".toByteArray(Charsets.US_ASCII) + ByteArray(64) { 0x11 }
        val c2paChunk2 = "jumb".toByteArray(Charsets.US_ASCII) + ByteArray(48) { 0x22 }
        val photoshop8Bim = "Photoshop 3.0\u00008BIM".toByteArray(Charsets.US_ASCII) + ByteArray(32) { 0x33 }

        val dirtyJpeg = injectSegmentsAfterSoi(
            baseJpeg,
            listOf(
                0xEB to c2paChunk1, // APP11 C2PA #1
                0xEB to c2paChunk2, // APP11 C2PA #2
                0xED to photoshop8Bim, // APP13 Photoshop 8BIM
            ),
        )

        val formatResult = ScrubberNativeBridge.detectMediaFormat(dirtyJpeg)
        assertTrue("Expected JPEG detection success", formatResult.isSuccess)
        assertEquals(MediaFormat.JPEG, formatResult.getOrThrow())

        val inspectResult = ScrubberNativeBridge.inspectMedia(dirtyJpeg)
        assertTrue("Expected inspectMedia success", inspectResult.isSuccess)
        val inspection = inspectResult.getOrThrow()
        assertTrue("Expected C2PA detection", inspection.hasC2pa)
        assertTrue("Expected Photoshop 8BIM detection", inspection.hasPhotoshopIrb)
        assertTrue(
            "Expected APP11 strip planned action",
            inspection.segments.any { it.markerHex.equals("0xFFEB", ignoreCase = true) && it.plannedAction == FfiPlannedAction.STRIP },
        )

        val cleanResult = ScrubberNativeBridge.cleanMedia(dirtyJpeg, verifyPixels = true)
        assertTrue("Expected cleanMedia success", cleanResult.isSuccess)
        val cleaned = cleanResult.getOrThrow()
        assertEquals(MediaFormat.JPEG, cleaned.format)
        assertNotNull("Expected pixel verification result", cleaned.verification)
        assertTrue("Expected bit-exact SHA-256 pixel identity", cleaned.verification!!.identical)
        assertTrue("Expected cleaned output smaller than dirty input", cleaned.cleanedBytes.size < dirtyJpeg.size)

        val reInspect = ScrubberNativeBridge.inspectMedia(cleaned.cleanedBytes).getOrThrow()
        assertFalse("Expected C2PA stripped", reInspect.hasC2pa)
        assertFalse("Expected Photoshop 8BIM stripped", reInspect.hasPhotoshopIrb)
    }

    @Test
    fun mediaStoreOutputWriterNeverOverwritesExistingEntry() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val writer = MediaStoreOutputWriter(context)
        val resolver = context.contentResolver
        val payload = createMinimalJpegBytes()
        val displayName = "jpgscrubber_inst_test_${System.currentTimeMillis()}.jpg"

        val first = writer.writeNewJpeg(
            cleanedBytes = payload,
            displayName = displayName,
        )
        val second = try {
            writer.writeNewJpeg(
                cleanedBytes = payload,
                displayName = displayName,
            )
        } catch (t: Throwable) {
            runCatching { resolver.delete(first.uri, null, null) }
            throw t
        }

        try {
            assertNotEquals("Each save must create a distinct MediaStore row", first.uri, second.uri)
            val firstBytes = resolver.openInputStream(first.uri)?.use { it.readBytes() }
            val secondBytes = resolver.openInputStream(second.uri)?.use { it.readBytes() }
            assertNotNull(firstBytes)
            assertNotNull(secondBytes)
            assertEquals(payload.size, firstBytes!!.size)
            assertEquals(payload.size, secondBytes!!.size)

            resolver.query(
                first.uri,
                arrayOf(MediaStore.Images.Media.IS_PENDING),
                null,
                null,
                null,
            )?.use { cursor ->
                assertTrue(cursor.moveToFirst())
                assertEquals(0, cursor.getInt(0))
            }
        } finally {
            runCatching { resolver.delete(first.uri, null, null) }
            runCatching { resolver.delete(second.uri, null, null) }
        }
    }

    @Test
    fun appRequestsZeroNetworkOrStoragePermissions() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        @Suppress("DEPRECATION")
        val pkgInfo = context.packageManager.getPackageInfo(
            context.packageName,
            PackageManager.GET_PERMISSIONS,
        )
        val requested = pkgInfo.requestedPermissions?.toSet().orEmpty()
        val forbidden = setOf(
            "android.permission.INTERNET",
            "android.permission.READ_MEDIA_IMAGES",
            "android.permission.READ_MEDIA_VIDEO",
            "android.permission.READ_MEDIA_VISUAL_USER_SELECTED",
            "android.permission.READ_EXTERNAL_STORAGE",
            "android.permission.WRITE_EXTERNAL_STORAGE",
            "android.permission.MANAGE_EXTERNAL_STORAGE",
        )
        val violations = requested.intersect(forbidden)
        assertTrue("Forbidden permissions requested: $violations", violations.isEmpty())
    }

    private fun createMinimalJpegBytes(): ByteArray {
        val bitmap = Bitmap.createBitmap(16, 16, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(Color.rgb(42, 128, 210))
        val out = ByteArrayOutputStream()
        bitmap.compress(Bitmap.CompressFormat.JPEG, 90, out)
        bitmap.recycle()
        return out.toByteArray()
    }

    private fun injectSegmentsAfterSoi(
        jpeg: ByteArray,
        segments: List<Pair<Int, ByteArray>>,
    ): ByteArray {
        assertTrue("Input must start with JPEG SOI marker", jpeg.size >= 2 && jpeg[0] == 0xFF.toByte() && jpeg[1] == 0xD8.toByte())
        val out = ByteArrayOutputStream()
        out.write(0xFF)
        out.write(0xD8)
        for ((marker, payload) in segments) {
            val length = payload.size + 2
            out.write(0xFF)
            out.write(marker)
            out.write((length ushr 8) and 0xFF)
            out.write(length and 0xFF)
            out.write(payload)
        }
        out.write(jpeg, 2, jpeg.size - 2)
        return out.toByteArray()
    }
}
