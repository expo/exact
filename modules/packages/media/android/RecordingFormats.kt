package exact.modules.exact_media

import android.hardware.camera2.CameraCharacteristics
import android.media.MediaCodecList
import android.media.MediaFormat
import android.media.MediaRecorder
import android.util.Size

/** A lens can list a rate that only its smaller outputs can deliver. */
internal class RecordingFormats(traits: CameraCharacteristics) {
    private val map = traits[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP]
    private val encoders = MediaCodecList(MediaCodecList.REGULAR_CODECS)
    val ranges = traits[CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES].orEmpty()

    fun accepts(size: Size, rate: Int): Boolean {
        val duration = map?.getOutputMinFrameDuration(MediaRecorder::class.java, size) ?: return false
        // Allow rounding to the nearest nanosecond. Zero means no timing information.
        if (duration > (1_000_000_000L + rate / 2) / rate) return false
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, size.width, size.height)
        format.setInteger(MediaFormat.KEY_FRAME_RATE, rate)
        return encoders.findEncoderForFormat(format) != null
    }
}
