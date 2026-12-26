package exact.android

import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaPlayer
import android.media.Pcm
import android.os.Handler
import exact.android.AudioPlaybackTest.Room
import exact.android.AudioPlaybackTest.Row
import kotlin.coroutines.Continuation
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.coroutines.startCoroutine
import kotlin.math.abs
import kotlin.system.exitProcess

/** Reads the level of sounds whose files have a known loudness. */
internal object PlaybackLevelTest {
    private const val PAUSED = 1
    private const val MUTED = 1 shl 2
    private const val NOTE = "https://example.org/note.mp3"
    private const val WIND = "https://example.org/wind.mp3"
    private const val LIVE = "https://example.org/live.mp3"
    private const val LONG = "https://example.org/long.mp3"
    private const val SLOW = "https://example.org/slow.mp3"

    /** A view that reads the level of `id`. */
    private class Reader(room: Room, id: String) {
        val context = ExactModuleContext(androidContext = room)
        val levels = ArrayList<Double>()
        var end: Result<Double>? = null

        init {
            suspend { room.playbackLevel(context, id) { levels += it } }.startCoroutine(
                object : Continuation<Double> {
                    override val context = EmptyCoroutineContext
                    override fun resumeWith(result: Result<Double>) { end = result }
                },
            )
            Handler.settle()
        }
    }

    /** Whether a reader waits for its next look. */
    private val looking get() = Handler.delayed.any { it.value == 60L }

    private fun look() {
        val next = Handler.delayed.single { it.value == 60L }
        Handler.delayed.remove(next)
        next.key.run()
    }

    private fun MediaPlayer.look(ms: Int, reader: Reader): Double {
        position = ms
        look()
        return reader.levels.last()
    }

    /** Whether the player was told last to start. */
    private fun MediaPlayer.runs() = take().split(' ').last { it == "start" || it == "pause" } == "start"

    private fun expect(level: Double, expected: Double, label: String) =
        check(abs(level - expected) < 0.001) { "$label: expected $expected, got $level" }

    private fun until(label: String, done: () -> Boolean) {
        val deadline = System.nanoTime() + 10_000_000_000
        while (!done()) {
            check(System.nanoTime() < deadline) { label }
            Thread.sleep(1)
        }
    }

    /** Lets the decoder reach the end of its file. */
    private fun decoded(files: Int) = until("the decoder does not end") {
        MediaExtractor.made.size == files && MediaExtractor.made.all { it.released }
    }

    @JvmStatic
    fun main(args: Array<String>) = try {
        run()
    } catch (e: Throwable) {
        // A decoder that still reads would keep the test from ending.
        e.printStackTrace()
        exitProcess(1)
    }

    private fun run() {
        // Each 10 ms has a loudness of its own.
        Pcm.files[NOTE] = Pcm(List(200) { (it * 37 % 100) / 100f })
        Pcm.files[WIND] = Pcm(List(100) { 0.25f })
        Pcm.files[LIVE] = Pcm(List(100) { 0.5f }, seconds = null)
        Pcm.files[LONG] = Pcm(List(100) { 0.5f }, seconds = 601.0)
        Pcm.files[SLOW] = Pcm(List(100) { 0.5f }, endless = true)
        followsTheFile()
        waitsAndGoesOn()
        findsTheSound()
        unfinished()
        failures()
        println("PlaybackLevelTest passed")
    }

    private fun at(ms: Int) = Pcm.files.getValue(NOTE).peaks[ms / 10].toDouble()

    private fun loudest(ms: Int, rate: Float = 1f) =
        ((ms - 60 * rate).toInt() / 10 + 1..ms / 10).maxOf { Pcm.files.getValue(NOTE).peaks.getOrElse(it) { 0f } }.toDouble()

    private fun followsTheFile() {
        for (floats in listOf(false, true)) {
            MediaCodec.floats = floats
            Pcm.files[NOTE] = Pcm(Pcm.files.getValue(NOTE).peaks, floats)
            for ((volume, rate) in listOf(1f to 1f, 0.5f to 1f, 1f to 2f, 1f to 0.5f)) {
                val room = Room()
                val reader = Reader(room, "note")
                check(reader.levels == listOf(0.0)) { "the first level is ${reader.levels}" }
                val files = MediaExtractor.made.size
                val player = room.open(Row(1, volume = volume, payload = NOTE, id = "note", rate = rate))
                Handler.settle()
                decoded(files + 1)
                for (ms in listOf(5, 63, 131, 400, 402, 789, 995)) {
                    expect(player.look(ms, reader), loudest(ms, rate) * volume, "$ms ms at $rate, floats $floats")
                }
                expect(player.look(1900, reader), loudest(1900, rate) * volume, "1900 ms at $rate, floats $floats")
                expect(player.look(2500, reader), 0.0, "after the file")
                room.send(Row(1, volume = volume, payload = NOTE, id = "note", rate = rate, flags = MUTED))
                expect(player.look(400, reader), 0.0, "muted")
                reader.context.close()
                look()
                check(reader.end?.isSuccess == true && !looking) { "it reads on after its view has gone" }
                room.onDestroy()
            }
        }
        MediaCodec.floats = false
        Pcm.files[NOTE] = Pcm(Pcm.files.getValue(NOTE).peaks)
    }

    private fun waitsAndGoesOn() {
        val room = Room()
        val files = MediaExtractor.made.size
        val player = room.open(Row(1, payload = NOTE, id = "note"))
        val reader = Reader(room, "note")
        decoded(files + 1)
        val levels = reader.levels.size
        for (step in 1..4) player.look(400, reader)
        check(reader.levels.size == levels + 1) { "an equal level is sent again" }
        expect(player.look(400, reader), 0.0, "a player that waits for its file")
        expect(player.look(460, reader), loudest(460), "a player that goes on")

        room.send(Row(1, PAUSED, payload = NOTE, id = "note"))
        expect(player.look(460, reader), 0.0, "a pause")
        check(!looking) { "it looks at a paused sound" }
        val silent = reader.levels.size
        room.send(Row(1, payload = NOTE, id = "note"))
        Handler.settle()
        check(reader.levels.size == silent && looking) { "Play gives the level before the pause" }
        expect(player.look(520, reader), loudest(520), "Play")
        check(MediaExtractor.made.size == files + 1) { "it read the file again after a pause" }

        room.connect()
        room.onStop()
        expect(player.look(550, reader), 0.0, "off screen")
        check(!looking && player.runs()) { "the sound that plays on off screen is looked at" }
        room.onStart()
        Handler.settle()
        expect(player.look(600, reader), loudest(600), "back on screen")

        expect(player.look(300, reader), at(300), "a move back")
        expect(player.look(1400, reader), at(1400), "a move ahead")
        expect(player.look(1460, reader), loudest(1460), "after a move")

        player.complete()
        expect(player.look(600, reader), 0.0, "the end")
        reader.context.close()
        Handler.settle()
        check(reader.end?.isSuccess == true) { "a sleeping reader does not end" }
        room.onDestroy()
    }

    private fun findsTheSound() {
        val room = Room()
        val files = MediaExtractor.made.size
        val wind = Row(1, payload = WIND, id = "wind")
        room.open(wind)
        val reader = Reader(room, "note")
        look()
        check(reader.levels == listOf(0.0) && MediaExtractor.made.size == files) { "it reads another sound" }
        val player = room.open(wind, Row(2, PAUSED, payload = NOTE, id = "note"))
        expect(player.look(300, reader), 0.0, "a paused sound beside one that plays")
        room.send(wind, Row(2, payload = NOTE, id = "note"))
        look()
        decoded(files + 1)
        expect(player.look(330, reader), loudest(330), "a second sound")
        room.send(Row(1, payload = WIND, id = "note"), Row(2, payload = NOTE, id = "other"))
        look()
        decoded(files + 2)
        look()
        expect(reader.levels.last(), 0.25, "a sound that gets the id")
        reader.context.close()
        look()
        room.onDestroy()
    }

    private fun unfinished() {
        val room = Room().apply { server = { it.replace("/served/", "/") } }
        val served = Row(1, payload = SLOW.replace(".org/", ".org/served/"), id = "note")
        val files = MediaExtractor.made.size
        val player = room.open(served)
        val reader = Reader(room, "note")
        while (reader.levels.last() == 0.0) player.look(player.position xor 10, reader)
        check(MediaExtractor.made.count { !it.released } == 1) { "no file is being read" }
        room.send(Row(1, PAUSED, payload = served.payload, id = "note"))
        look()
        decoded(files + 1)
        room.send(served)
        look()
        until("Play does not read the file again") { MediaExtractor.made.size == files + 2 }
        reader.context.close()
        look()
        decoded(files + 2)
        room.onDestroy()
    }

    private fun failures() {
        for (source in listOf(LIVE, LONG, "https://example.org/gone.mp3")) {
            val room = Room()
            val files = MediaExtractor.made.size
            val player = room.open(Row(1, payload = source, id = "note"))
            val reader = Reader(room, "note")
            decoded(files + 1)
            look()
            check(reader.end?.isFailure == true && !looking) { "$source has a level" }
            check(player.runs()) { "$source stops" }
            room.onDestroy()
        }
    }
}
