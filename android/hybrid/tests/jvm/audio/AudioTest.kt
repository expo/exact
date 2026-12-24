package exact.local.audio

import android.content.Context
import android.media.AudioTrack
import exact.android.ExactModuleContext
import kotlin.coroutines.Continuation
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.coroutines.startCoroutine

data class SoundCue(val sample: Long, val atMs: Double, val gain: Double)
data class TransportPosition(val take: Double, val timeMs: Double)

private fun <T> call(body: suspend () -> T): Result<T> {
    var reply: Result<T>? = null
    body.startCoroutine(Continuation(EmptyCoroutineContext) { reply = it })
    return checkNotNull(reply)
}

fun main() {
    val session = ExactModuleContext()
    fun lease() = ExactModuleContext(androidContext = Context(), session = session)
    fun start(at: Double = 1.25) = call {
        val cue = SoundCue(0, at, 0.5)
        scheduleSounds(lease(), 100, listOf("AEAAwA=="), listOf(cue, cue.copy(gain = 1.0)))
    }
    fun expect(take: Double, ms: Double) {
        val position = call { transportTime(lease()) }.getOrThrow()
        check(position == TransportPosition(take, ms)) { "Expected $take at $ms, got $position" }
    }

    // Interleave a rejected replacement with a valid take still being prepared.
    AudioTrack.onWrite = { check(start(99.999).exceptionOrNull() is IllegalArgumentException) }
    val take = start().getOrThrow()
    val first = AudioTrack.latest
    check(first.playing)
    first.playbackHeadPosition = -1
    expect(take, 0.0)
    first.playbackHeadPosition = 3000
    expect(take, 62.5)
    val next = start().getOrThrow()
    val second = AudioTrack.latest
    check(first.released && next > take)
    first.listener.onMarkerReached(first)
    expect(next, 0.0)
    second.listener.onMarkerReached(second)
    expect(next, 100.0)
    check(second.released)

    start().getOrThrow()
    val old = AudioTrack.latest
    AudioTrack.failPlay = true
    check(start().isFailure && old.released && AudioTrack.latest.released)
    expect(0.0, 0.0)
    AudioTrack.failPlay = false

    AudioTrack.onWrite = { call { stopTransport(lease()) }.getOrThrow() }
    check(start().isFailure && AudioTrack.latest.released && !AudioTrack.latest.playing)
    start().getOrThrow()
    val active = AudioTrack.latest
    AudioTrack.onWrite = { session.close() }
    check(start().isFailure && active.released && AudioTrack.latest.released)
    println("AudioTest passed")
}
