package exact.modules.exact_media

import android.app.Activity
import android.hardware.camera2.CameraManager
import android.media.AudioRecord
import android.media.MediaCodec
import android.media.MediaMuxer
import android.os.Handler
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import kotlin.coroutines.Continuation
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.coroutines.startCoroutine

fun main() {
    val cases = listOf(
        "normal", "opening", "small", "slow", "gap", "early", "sleep", "large", "unavailable", "inactive", "late",
    )
    val failures = cases.mapNotNull { name -> runCatching { take(name) }.exceptionOrNull()?.let { "$name $it" } }
    check(failures.isEmpty()) { failures }
    val second = 1_000_000_000L
    val gate = MovieSound()
    fun packet(start: Long?, expected: Int) {
        val samples = ShortArray(480) { 42 }
        gate.silence(samples, samples.size, start)
        check(samples.all { it.toInt() == expected }) { "Unexpected sample at $start ns" }
    }

    // Deliver the whole take after unmute, including packets across both boundaries.
    gate.setMuted(true, second)
    gate.setMuted(true, second + 1)
    gate.setMuted(false, 2 * second)
    packet(null, 0)
    packet(second / 2, 42)
    // On the emulator an AAC tail extended 79 ms past the last enabled PCM.
    packet(second - 80_000_000, 0)
    packet(second - 1, 0)
    packet(second + second / 2, 0)
    packet(2 * second - 1, 0)
    packet(2 * second, 42)
    packet(second, 0)

    val live = MovieSound()
    val tail = ShortArray(480) { 42 }
    check(!live.silence(tail, tail.size, second - 80_000_000, second - 1))
    live.setMuted(true, second)
    check(live.silence(tail, tail.size, second - 80_000_000, second + 20_000_000))
    check(tail.all { it.toInt() == 0 })

    val quiet = MovieSound()
    quiet.setMuted(true, 0)
    val samples = ShortArray(480) { 42 }
    quiet.silence(samples, samples.size, 0)
    check(samples.all { it.toInt() == 0 })
}

private fun <T> launch(block: suspend () -> T): () -> Result<T> {
    var answer: Result<T>? = null
    block.startCoroutine(Continuation(EmptyCoroutineContext) { answer = it })
    return { checkNotNull(answer) }
}

private fun take(case: String) {
    val activity = Activity()
    activity.granted.addAll(listOf("android.permission.CAMERA", "android.permission.RECORD_AUDIO"))
    val context = ExactModuleContext(androidContext = activity)
    val provider = VideoProvider()
    CameraManager.ready = case != "opening"
    MediaCodec.slow = case == "slow"
    MediaCodec.earlyAudio = case == "early"
    MediaCodec.gap = if (case == "gap") 15_000_000L else 0L
    MediaCodec.capacity = if (case in listOf("small", "gap", "slow")) 256 else 2048
    MediaCodec.shift = if (case == "sleep") 3_600_000_000L else 0L
    AudioRecord.minimum = if (case == "large") 400_000 else 1
    AudioRecord.available = case != "unavailable"
    fun mute() = launch { provider.setVideoRecordingMuted(context, true) }()
    fun refused() = check((mute().exceptionOrNull() as? ExactCallFailure)?.code == "NotRecording")
    try {
        if (case == "inactive") return refused()
        val started = launch { provider.startVideoRecording(context, null, null, null, null, 40) }
        if (!CameraManager.ready) {
            mute().getOrThrow()
            val device = checkNotNull(CameraManager.last)
            device.callback.onOpened(device)
        }
        if (!AudioRecord.available) {
            check((started().exceptionOrNull() as? ExactCallFailure)?.code == "Unavailable")
            return
        }
        started().getOrThrow()
        if (MediaCodec.earlyAudio) Handler.timers.entries.single { it.value == 10L }.key.run()
        Handler.timers.entries.single { it.value == 40L }.key.run()
        if (case == "late") refused()
        launch { provider.stopVideoRecording(context) }().getOrThrow()
        check(MediaMuxer.tracks.size == 2)
        for (times in MediaMuxer.tracks.values) check(times.first() == 0L && times.last() == 40_000L)
        check(MediaCodec.pcm.size == 1920)
        MediaCodec.pcm.forEachIndexed { index, sample ->
            val quiet = case == "opening" || case == "gap" && index < 720
            check(sample.toInt() == if (quiet) 0 else 42) { "Unexpected sample at $index" }
        }
    } finally {
        provider.close()
        Handler.timers.clear()
        activity.cacheDir.deleteRecursively()
    }
}
