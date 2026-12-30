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
        if (rate <= 0 || size.width <= 0 || size.height <= 0) return false
        val duration = map?.getOutputMinFrameDuration(MediaRecorder::class.java, size) ?: return false
        // Nominal rates include 1000/1001 timing rounded up to a whole nanosecond.
        if (duration > (1_001_000_000L + rate - 1) / rate) return false
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, size.width, size.height)
        format.setInteger(MediaFormat.KEY_FRAME_RATE, rate)
        return encoders.findEncoderForFormat(format) != null
    }
}
