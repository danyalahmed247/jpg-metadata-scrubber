package app.jpgscrubber.bridge

import uniffi.scrubber_ffi.FfiCleanOutput
import uniffi.scrubber_ffi.FfiInspectionReport
import uniffi.scrubber_ffi.FfiScrubberException
import uniffi.scrubber_ffi.MediaFormat
import uniffi.scrubber_ffi.cleanMedia as ffiCleanMedia
import uniffi.scrubber_ffi.detectMediaFormat as ffiDetectMediaFormat
import uniffi.scrubber_ffi.engineVersion as ffiEngineVersion
import uniffi.scrubber_ffi.inspectMedia as ffiInspectMedia

/**
 * Typed domain errors mapped cleanly from the UniFFI native boundary.
 */
sealed class ScrubberNativeError(message: String, cause: Throwable? = null) : Exception(message, cause) {
    class UnsupportedFormat(val reason: String, cause: Throwable? = null) : ScrubberNativeError(reason, cause)
    class InvalidMedia(val reason: String, cause: Throwable? = null) : ScrubberNativeError(reason, cause)
    class TruncatedData(val reason: String, cause: Throwable? = null) : ScrubberNativeError(reason, cause)
    class DecodeFailed(val reason: String, cause: Throwable? = null) : ScrubberNativeError(reason, cause)
    class VerificationMismatch(val reason: String, cause: Throwable? = null) : ScrubberNativeError(reason, cause)
    class Internal(val reason: String, cause: Throwable? = null) : ScrubberNativeError(reason, cause)
}

/**
 * Thin interface over the native Rust `scrubber-ffi` engine so JVM unit tests
 * can substitute deterministic fakes without loading `libscrubber_ffi.so`.
 */
interface ScrubberEngine {
    fun engineVersion(): String
    fun detectMediaFormat(data: ByteArray): Result<MediaFormat>
    fun inspectMedia(data: ByteArray): Result<FfiInspectionReport>
    fun cleanMedia(data: ByteArray, verifyPixels: Boolean): Result<FfiCleanOutput>
}

/**
 * Production bridge delegating directly to the UniFFI-generated Kotlin bindings.
 */
object ScrubberNativeBridge : ScrubberEngine {

    override fun engineVersion(): String = ffiEngineVersion()

    override fun detectMediaFormat(data: ByteArray): Result<MediaFormat> =
        runCatchingNative { ffiDetectMediaFormat(data) }

    override fun inspectMedia(data: ByteArray): Result<FfiInspectionReport> =
        runCatchingNative { ffiInspectMedia(data) }

    override fun cleanMedia(data: ByteArray, verifyPixels: Boolean): Result<FfiCleanOutput> =
        runCatchingNative { ffiCleanMedia(data, verifyPixels) }

    private inline fun <T> runCatchingNative(block: () -> T): Result<T> = try {
        Result.success(block())
    } catch (e: FfiScrubberException) {
        Result.failure(mapFfiException(e))
    } catch (t: Throwable) {
        Result.failure(ScrubberNativeError.Internal(t.message ?: "Unknown native error", t))
    }

    internal fun mapFfiException(e: FfiScrubberException): ScrubberNativeError = when (e) {
        is FfiScrubberException.UnsupportedFormat ->
            ScrubberNativeError.UnsupportedFormat(e.reason, e)
        is FfiScrubberException.InvalidMedia ->
            ScrubberNativeError.InvalidMedia(e.reason, e)
        is FfiScrubberException.TruncatedData ->
            ScrubberNativeError.TruncatedData(e.reason, e)
        is FfiScrubberException.DecodeFailed ->
            ScrubberNativeError.DecodeFailed(e.reason, e)
        is FfiScrubberException.VerificationMismatch ->
            ScrubberNativeError.VerificationMismatch(e.reason, e)
        is FfiScrubberException.Internal ->
            ScrubberNativeError.Internal(e.reason, e)
    }
}

