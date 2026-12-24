package app.jpgscrubber

import app.jpgscrubber.storage.UserPreferences
import app.jpgscrubber.bridge.ScrubberEngine
import app.jpgscrubber.bridge.ScrubberNativeBridge
import app.jpgscrubber.bridge.ScrubberNativeError
import app.jpgscrubber.model.ScrubItemState
import app.jpgscrubber.model.computeVersionCode
import app.jpgscrubber.model.resolveUniqueFileName
import app.jpgscrubber.ui.ScrubberBatchController
import app.jpgscrubber.ui.ScrubberStorageGateway
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.scrubber_ffi.FfiCleanOutput
import uniffi.scrubber_ffi.FfiCleanReport
import uniffi.scrubber_ffi.FfiInspectionReport
import uniffi.scrubber_ffi.FfiPixelVerification
import uniffi.scrubber_ffi.FfiScrubberException
import uniffi.scrubber_ffi.MediaFormat

class ScrubberCoreLogicTest {

    @Test
    fun resolveUniqueFileName_appendsNumericSuffixes() {
        val existing = setOf("photo.jpg", "photo_1.jpg", "photo_2.jpg")
        assertEquals("other.jpg", resolveUniqueFileName(existing, "other.jpg"))
        assertEquals("photo_3.jpg", resolveUniqueFileName(existing, "photo.jpg"))
    }

    @Test
    fun resolveUniqueFileName_handlesExtensionlessAndBlankNames() {
        val existing = setOf("README", "cleaned.jpg")
        assertEquals("README_1", resolveUniqueFileName(existing, "README"))
        assertEquals("cleaned_1.jpg", resolveUniqueFileName(existing, "   "))
    }

    @Test
    fun computeVersionCode_matchesBumpVersionScriptFormula() {
        val cases = listOf(
            "1.0.0" to 1_000_099,
            "1.1.0-alpha.1" to 1_010_001,
            "1.1.0-beta.1" to 1_010_051,
            "1.1.0-beta.2" to 1_010_052,
            "1.1.0-rc.1" to 1_010_081,
            "1.1.0" to 1_010_099,
            "1.1.1" to 1_010_199,
            "2.0.0" to 2_000_099,
        )
        var prev = 0
        for ((semver, expected) in cases) {
            val actual = computeVersionCode(semver)
            assertEquals("Mismatch for $semver", expected, actual)
            assertTrue("Non-monotonic for $semver", actual > prev)
            prev = actual
        }
    }

    @Test(expected = IllegalArgumentException::class)
    fun computeVersionCode_rejectsInvalidSemver() {
        computeVersionCode("v1.0.0")
    }

    @Test
    fun mapFfiException_mapsUnsupportedFormatAndMismatch() {
        val unsupported = ScrubberNativeBridge.mapFfiException(
            FfiScrubberException.UnsupportedFormat("PNG not yet supported"),
        )
        assertTrue(unsupported is ScrubberNativeError.UnsupportedFormat)
        assertEquals("PNG not yet supported", unsupported.message)

        val mismatch = ScrubberNativeBridge.mapFfiException(
            FfiScrubberException.VerificationMismatch("SHA-256 mismatch"),
        )
        assertTrue(mismatch is ScrubberNativeError.VerificationMismatch)
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    @Test
    fun batchController_transitionsReadyToCleanedAndHandlesUnsupportedFormat() = runTest {
        val dispatcher = StandardTestDispatcher(testScheduler)
        val jpegUri = "content://test/photo.jpg"
        val pngUri = "content://test/image.png"

        val fakeEngine = object : ScrubberEngine {
            override fun engineVersion(): String = "1.0.0"
            override fun detectMediaFormat(data: ByteArray): Result<MediaFormat> =
                if (data.firstOrNull() == 0xFF.toByte()) {
                    Result.success(MediaFormat.JPEG)
                } else {
                    Result.failure(ScrubberNativeError.UnsupportedFormat("PNG not yet supported"))
                }

            override fun inspectMedia(data: ByteArray): Result<FfiInspectionReport> =
                if (data.firstOrNull() == 0xFF.toByte()) {
                    Result.success(sampleInspectionReport(width = 4000u, height = 3000u))
                } else {
                    Result.failure(ScrubberNativeError.UnsupportedFormat("PNG not yet supported"))
                }

            override fun cleanMedia(data: ByteArray, verifyPixels: Boolean): Result<FfiCleanOutput> =
                Result.success(
                    FfiCleanOutput(
                        format = MediaFormat.JPEG,
                        cleanedBytes = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xD9.toByte()),
                        report = FfiCleanReport(
                            bytesBefore = 1000uL,
                            bytesAfter = 800uL,
                            bytesRemoved = 200uL,
                            segmentsKept = 5uL,
                            segmentsStripped = 2uL,
                            segmentsSanitized = 1uL,
                            c2paBytesRemoved = 150uL,
                            app1BytesRemoved = 50uL,
                            app13BytesRemoved = 0uL,
                            app12BytesRemoved = 0uL,
                            comBytesRemoved = 0uL,
                            otherMetadataBytesRemoved = 0uL,
                            trailingBytesRemoved = 0uL,
                            iccBytesPreserved = 0uL,
                            orientationPreserved = null,
                        ),
                        verification = if (verifyPixels) {
                            FfiPixelVerification(
                                identical = true,
                                sha256Before = "abc",
                                sha256After = "abc",
                                width = 4000u,
                                height = 3000u,
                                channels = 3u,
                            )
                        } else {
                            null
                        },
                    ),
                )
        }

        val fakeStorage = object : ScrubberStorageGateway {
            override fun readBytes(uri: String): ByteArray = when (uri) {
                jpegUri -> byteArrayOf(0xFF.toByte(), 0xD8.toByte())
                else -> byteArrayOf(0x89.toByte(), 0x50.toByte())
            }

            override fun resolveFile(uri: String): Triple<String, Long, String?> =
                Triple(uri.substringAfterLast('/'), 1000L, null)

            override fun discoverTree(
                treeUri: String,
                excludeTreeUri: String?,
            ): List<Triple<String, String, Pair<Long, String?>>> = emptyList()

            override fun writeOutput(
                prefs: UserPreferences,
                inputUri: String,
                displayName: String,
                relativeSubdir: String?,
                cleanedBytes: ByteArray,
            ): Pair<String, String> =
                "content://media/external/images/media/99" to "Pictures/JPGScrubber/$displayName"

            override fun writeForShare(displayName: String, cleanedBytes: ByteArray): String =
                "content://app.jpgscrubber.fileprovider/shared_cleaned/$displayName"

            override fun purgeExpiredShareCache() = Unit
        }

        val controller = ScrubberBatchController(
            engine = fakeEngine,
            storage = fakeStorage,
            ioDispatcher = dispatcher,
            computeDispatcher = dispatcher,
        )

        controller.enqueueUris(listOf(jpegUri, pngUri))
        testScheduler.advanceUntilIdle()

        assertEquals(2, controller.items.value.size)
        assertTrue(controller.items.value[0].state is ScrubItemState.Ready)
        assertTrue(controller.items.value[1].state is ScrubItemState.Failed)
        assertEquals(1, controller.summary.value.readyCount)
        assertEquals(1, controller.summary.value.failedCount)

        // Check concurrency heuristic
        assertEquals(
            2,
            ScrubberBatchController.computeConcurrencyPermits(true, controller.items.value),
        )
        assertEquals(
            4,
            ScrubberBatchController.computeConcurrencyPermits(false, controller.items.value),
        )

        controller.cleanAll(UserPreferences(verifyPixelsEnabled = true))
        testScheduler.advanceUntilIdle()

        val cleanedState = controller.items.value[0].state
        assertTrue(cleanedState is ScrubItemState.Cleaned)
        assertEquals(200L, controller.summary.value.totalBytesRemoved)
        assertTrue(controller.summary.value.allPixelsVerified)
        assertFalse(controller.isProcessing.value)
    }

    private fun sampleInspectionReport(width: UShort, height: UShort): FfiInspectionReport =
        FfiInspectionReport(
            format = MediaFormat.JPEG,
            totalBytes = 1000uL,
            width = width,
            height = height,
            components = 3u,
            isProgressive = false,
            jfifXDpi = 72u,
            jfifYDpi = 72u,
            segments = emptyList(),
            hasC2pa = true,
            c2paBytes = 150uL,
            c2paSegments = 1uL,
            c2paIndicators = listOf("jumb"),
            hasAiSourceTag = false,
            digitalSourceType = null,
            hasPhotoshopIrb = false,
            hasDucky = false,
            hasXmp = false,
            hasExif = true,
            exifOrientation = 1u,
            hasIccProfile = false,
            iccBytes = 0uL,
            hasAdobeApp14 = false,
            adobeColorTransform = null,
            trailingBytesAfterEoi = 0uL,
            estimatedRemovableBytes = 200uL,
        )
}

