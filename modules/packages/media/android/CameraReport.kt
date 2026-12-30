package exact.modules.exact_media.photo

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CaptureRequest
import android.media.MediaRecorder
import android.util.Range
import android.util.Size
import exact.modules.exact_media.RecordingFormats
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.CompletableFuture

private fun Size.picture() = JSONObject().put("width", width).put("height", height)
private fun Range<Int>.limits() = JSONObject().put("min", lower).put("max", upper)

private fun capabilities(info: CameraCharacteristics): JSONObject {
    val formats = RecordingFormats(info)
    val sizes = info[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP]
        ?.getOutputSizes(MediaRecorder::class.java).orEmpty()
    val ranges = formats.ranges.distinct()
    val pairs = JSONArray()
    val rates = mutableListOf<Range<Int>>()
    for (size in sizes.distinct()) {
        for (range in ranges) {
            if (range.lower < 0 || !formats.accepts(size, range.upper)) continue
            pairs.put(size.picture().put("frameRate", range.limits()))
            rates.add(range)
        }
    }
    val limits = if (rates.isEmpty()) JSONObject.NULL
        else Range(rates.minOf { it.lower }, rates.maxOf { it.upper }).limits()
    return JSONObject().put("formats", pairs).put("frameRate", limits)
}

internal fun Preview.watchSettings(info: CameraCharacteristics, buffer: Size): (CaptureRequest) -> Unit {
    val camera = device
    val formats = CompletableFuture.supplyAsync { capabilities(info) }
    var latest: CaptureRequest? = null
    val target = CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE
    return watch@{ request ->
        val rate = request[target]?.upper?.takeIf { it > 0 }
        // A still photo restores the same preview on this lens and buffer.
        if (latest != null && latest?.get(target)?.upper == rate) return@watch
        latest = request
        formats.whenCompleteAsync({ supported, error ->
            if (device !== camera || latest !== request) return@whenCompleteAsync
            val settings = buffer.picture().put("facingMode", facing)
            settings.put("frameRate", rate ?: JSONObject.NULL)
            if (error != null) android.util.Log.e("Viewfinder", "Cannot list recording formats", error)
            val limits = supported ?: JSONObject().put("formats", JSONArray()).put("frameRate", JSONObject.NULL)
            report(JSONObject().put("settings", settings).put("capabilities", limits))
        }, executor)
    }
}
