package exact.android

import android.graphics.SurfaceTexture
import android.media.MediaPlayer
import android.os.Handler
import android.view.TextureView
import exact.android.VideoPlaybackTest.Clip
import java.io.File
import java.nio.file.Files

internal object VideoCutPlaybackTest {
    private const val FILE = "app:/data/clip.mp4"
    private const val SHORT = "0:2,5:6"
    private const val LONG = "0:2,5:8"

    private fun Clip.preview(list: String, paused: Boolean = false, position: Float = -1f, rate: Float = 1f) {
        val flags = (1 shl 14) or PLAYER_TICKS or (if (paused) 1 else 0)
        row(flags, file = "$FILE\u0000$list", position = position, rate = rate)
    }

    private fun movie(list: String, paused: Boolean = false, position: Float = -1f, test: Clip.() -> Unit) {
        val storage = Files.createTempDirectory("exact-cuts").toFile()
        try {
            val clip = Clip {
                context.storage = storage
                context.cacheDir.mkdirs()
                val data = File(context.filesDir, "data").apply { mkdirs() }
                File(data, "clip.mp4").createNewFile()
                hear()
                preview(list, paused, position)
            }
            try {
                Handler.runNext()
                clip.test()
            } finally {
                clip.host.onDestroy()
            }
        } finally {
            storage.deleteRecursively()
        }
    }

    private fun prepared(): MediaPlayer {
        Handler.runNext()
        return MediaPlayer.latest.also { it.prepare() }
    }

    private fun joins() = movie("0:2,5:6,9:10") {
        val samples = player.source.map { it.code }
        check(samples == (0..7) + (20..23) + (36..39)) { "copied $samples" }
        player.prepare()
        player.runs(1f)
        heard.expect("durationchange 10.0, play, playing 0.0", "one source and one start")
        player.position = 2000
        Handler.settle()
        heard.expect("timeupdate 2.0, ended", "first cut")
        player.complete()
        heard.expect("timeupdate 6.0, ended, timeupdate 10.0, ended", "last two cuts")
        told("volume 1.0,1.0 start", "no seek at a join")
    }

    private fun tickAtJoin() = movie(SHORT) {
        player.prepare()
        heard.strike(player, 2019)
        Handler.settle()
        heard.expect("durationchange 10.0, play, timeupdate 2.0, ended, timeupdate 5.019", "tick before boundary timer")
    }

    private fun replay() = movie(SHORT) {
        player.prepare()
        player.complete()
        heard.expect("durationchange 10.0, play, timeupdate 2.0, ended, timeupdate 6.0, ended", "first play")
        preview(SHORT, paused = true)
        preview(SHORT)
        told("volume 1.0,1.0 start seek 0", "rewind")
        player.complete()
        heard.expect("play", "late completion while rewinding")
        player.finishSeek(0)
        player.position = 2000
        Handler.settle()
        heard.expect("timeupdate 0.0, timeupdate 2.0, ended", "the replay crosses the first boundary")
    }

    private fun edit() = movie(LONG, paused = true) {
        player.prepare()
        player.finishSeek(0)
        seek(3500)
        player.finishSeek(2000)
        heard.expect("durationchange 10.0, timeupdate 5.0", "seek into a gap")
        seek(5500)
        player.finishSeek(2500)
        preview("1:2,5:7", paused = true)
        val edited = prepared()
        check(player.released && edited.take() == "volume 1.0,1.0 seek 1500 closest")
        edited.finishSeek(1500)
        check(edited.currentPosition == 5500)
        seek(9000)
        edited.finishSeek(3000)
        heard.expect("timeupdate 5.5, timeupdate 7.0", "edit and seek past the new end")
    }

    private fun shorten() = movie(LONG) {
        player.prepare()
        player.position = 4500
        Handler.settle()
        heard.expect("durationchange 10.0, play, timeupdate 2.0, ended", "playing at 7.5")
        preview(SHORT)
        val shorter = prepared()
        heard.expect("", "still seeking to the new end")
        shorter.finishSeek(3000)
        val calls = shorter.take()
        check(calls == "volume 1.0,1.0 seek 3000 closest") { "shortened past the playhead: $calls" }
        heard.expect("timeupdate 6.0, ended", "end of shorter preview")
        preview(SHORT, paused = true)
        preview(SHORT)
        check(shorter.take() == "seek 0")
    }

    private fun extend() = movie(SHORT, paused = true, position = 8f) {
        player.prepare()
        player.finishSeek(3000)
        check(player.currentPosition == 6000)
        preview(LONG, paused = true, position = 8f)
        val longer = prepared()
        longer.finishSeek(3000)
        preview(LONG, position = 8f)
        val calls = longer.take()
        check(calls == "volume 1.0,1.0 seek 3000 closest start") { "resume at 6: $calls" }
    }

    private fun extendAndPlay() = movie(SHORT) {
        player.prepare()
        player.complete()
        preview(SHORT, paused = true)
        preview(LONG)
        val longer = prepared()
        longer.finishSeek(3000)
        val calls = longer.take()
        check(calls == "volume 1.0,1.0 seek 3000 closest start") { "extend and play at 6: $calls" }
    }

    private fun rate() = movie(SHORT) {
        player.prepare()
        player.position = 1900
        Handler.settle()
        preview(SHORT, rate = 4f)
        Handler.settle()
        val delay = Handler.delayed.single { it.key === player }.value
        check(delay == 25L) { "100 ms left at four times speed: $delay ms" }
    }

    private fun replaceDuringPreparation() = movie(SHORT) {
        player.prepare()
        preview("0.5:2")
        val invalid = MediaPlayer.latest
        preview(LONG)
        repeat(2) { Handler.runNext() }
        val latest = MediaPlayer.latest
        check(invalid.released && !latest.released && latest.source != null)
        heard.expect("durationchange 10.0, play", "failure of a replaced preview")
    }

    private fun failure() = movie("0.5:2") {
        heard.expect("error", "the first sample is not a keyframe")
        check(player.released)
    }

    private fun Clip.background(list: String) {
        row(64 or PLAYER_TICKS or ExactVideoHost.FLAG_CUTS, file = "$FILE\u0000$list")
    }

    private fun title() = movie(SHORT) {
        background(SHORT)
        player.prepare()
        val service = PlaybackService()
        service.onStartCommand(context.serviceIntent, 0, 1)
        check(service.notification.title == "Reader") { "title: ${service.notification.title}" }
        service.onDestroy()
    }

    private fun detached() = movie(SHORT) {
        background(SHORT)
        player.prepare()
        player.position = 1500
        val surfaces = (layout.getChildAt(0) as TextureView).surfaceTextureListener
        surfaces.onSurfaceTextureDestroyed(SurfaceTexture())
        check(!player.released)
        background(LONG)
        check(player.released) { "kept the shorter preview" }
        surfaces.onSurfaceTextureAvailable(SurfaceTexture(), 100, 100)
        val longer = prepared()
        longer.finishSeek(1500)
        check(longer.source.length == 20 && longer.currentPosition == 1500)
    }

    private fun toggleDetached() = movie(SHORT) {
        player.prepare()
        row(64 or PLAYER_TICKS, file = FILE)
        val whole = MediaPlayer.latest
        whole.prepare()
        whole.finishSeek(1500)
        val surfaces = (layout.getChildAt(0) as TextureView).surfaceTextureListener
        surfaces.onSurfaceTextureDestroyed(SurfaceTexture())
        check(!whole.released)
        background(SHORT)
        if (heard.ticking) heard.strike(whole, 1501)
        check(whole.released) { "kept the whole file" }
    }

    private fun replayAfterResume() = movie(SHORT) {
        player.prepare()
        player.complete()
        preview(SHORT, paused = true)
        preview("1:2,5:6")
        host.onPause()
        val next = prepared()
        next.finishSeek(0)
        host.onResume()
        val calls = next.take()
        check(calls == "volume 1.0,1.0 seek 0 closest start") { "replay on resume: $calls" }
    }

    private fun trimDuringPause() = movie(LONG) {
        player.prepare()
        player.position = 4500
        preview(SHORT)
        host.onPause()
        val next = prepared()
        next.finishSeek(3000)
        host.onResume()
        heard.expect("durationchange 10.0, play, timeupdate 6.0, ended", "trim while held")
    }

    private fun openPastEnd() = movie(SHORT, position = 8f) {
        player.prepare()
        heard.expect("durationchange 10.0", "positioning at the end")
        player.finishSeek(3000)
        heard.expect("timeupdate 6.0, ended", "positioned at the end")
    }

    private fun roundedSeek() = movie(SHORT) {
        player.prepare()
        seek(3500)
        player.finishSeek(1999)
        heard.expect("durationchange 10.0, play, timeupdate 5.0", "rounded seek to the second cut")
    }

    private fun failedClock() = movie(SHORT) {
        player.prepare()
        player.invalidParams = true
        Handler.settle()
        check(Handler.delayed.none { it.key === player })
        player.fail()
        heard.expect("durationchange 10.0, play, error", "an error before the timer ran")
    }

    private fun stoppedClock() = movie(SHORT) {
        player.prepare()
        player.playbackParams.setSpeed(0f)
        Handler.settle()
        check(Handler.delayed.none { it.key === player }) { "timer running at speed zero" }
    }

    private fun roundedSync() = movie("0.999999:2,5.000001:6") {
        heard.expect("", "sync timestamps within one microsecond")
        check(player.source.map { it.code } == (4..7) + (20..23))
    }

    @JvmStatic fun main(args: Array<String>) {
        title()
        detached()
        toggleDetached()
        replayAfterResume()
        trimDuringPause()
        openPastEnd()
        roundedSeek()
        failedClock()
        stoppedClock()
        roundedSync()
        joins()
        tickAtJoin()
        replay()
        edit()
        shorten()
        extend()
        extendAndPlay()
        rate()
        failure()
        replaceDuringPreparation()
        println("VideoCutPlaybackTest passed")
    }
}
