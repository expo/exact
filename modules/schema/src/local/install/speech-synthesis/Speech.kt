package exact.local.speech_synthesis

import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import exact.android.ExactModuleContext
import java.util.Locale
import java.util.UUID
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.coroutines.startCoroutine
import kotlin.coroutines.suspendCoroutine

private fun ExactModuleContext.reader() = service(Reader::class.java) { Reader() }

suspend fun speak(
    context: ExactModuleContext, text: String, lang: String, rate: Double?
): SpeechUtteranceInfo {
    val reader = context.reader()
    return suspendCoroutine { reply ->
        reader.main.post { suspend { reader.speak(context, text, lang, rate) }.startCoroutine(reply) }
    }
}

suspend fun speechSynthesisEnd(context: ExactModuleContext, utterance: String): SpeechSynthesisEnd {
    val reader = context.reader()
    return suspendCoroutine { reply -> reader.main.post { reader.end(utterance, reply) } }
}

suspend fun cancelSpeech(context: ExactModuleContext) {
    val reader = context.reader()
    suspendCoroutine<Unit> { reply ->
        reader.main.post { reply.resumeWith(runCatching { reader.stop() }) }
    }
}

suspend fun speechSynthesisState(
    context: ExactModuleContext, emit: suspend (SpeechSynthesisState) -> Unit
): SpeechSynthesisState {
    val reader = context.reader()
    val subscription = Subscription()
    context.onStop { reader.main.post { reader.remove(subscription) } }
    var last: SpeechSynthesisState? = null
    while (true) {
        val previous = last
        last = suspendCoroutine<SpeechSynthesisState?> { next ->
            reader.main.post { reader.read(subscription, previous, next) }
        } ?: return last ?: reader.idle
        emit(last)
    }
}

private class Subscription {
    var closed = false
    var waiting: Continuation<SpeechSynthesisState?>? = null
}

// Serialize engine callbacks, subscription changes and foreground requests on the main looper.
private class Reader : UtteranceProgressListener(), AutoCloseable {
    val main = Handler(Looper.getMainLooper())
    val idle = SpeechSynthesisState(utterance = "", charIndex = 0.0, charLength = 0.0)
    private var engine: TextToSpeech? = null
    private var initializing: Continuation<Int>? = null
    private var closed = false
    private var text = ""
    private var began = false
    // How the last utterances ended, for a caller that asks later.
    private val ends = ArrayDeque<SpeechSynthesisEnd>()
    private val waiting = mutableListOf<Continuation<SpeechSynthesisEnd>>()
    private val readers = mutableSetOf<Subscription>()
    private var state = idle
        set(value) {
            if (field == value) return
            field = value
            for (sub in readers) {
                val next = sub.waiting ?: continue
                sub.waiting = null
                next.resume(value)
            }
        }

    fun read(sub: Subscription, last: SpeechSynthesisState?, next: Continuation<SpeechSynthesisState?>) {
        if (closed || sub.closed) return next.resume(null)
        readers.add(sub)
        if (last === state) sub.waiting = next else next.resume(state)
    }

    fun remove(sub: Subscription) {
        readers.remove(sub)
        sub.closed = true
        sub.waiting?.resume(null)
        sub.waiting = null
    }

    private fun onMain(action: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) action() else main.post(action)
    }

    fun end(id: String, reply: Continuation<SpeechSynthesisEnd>) {
        val end = ends.find { it.utterance == id }
        when {
            end != null -> reply.resume(end)
            id.isNotEmpty() && id == state.utterance -> waiting.add(reply)
            else -> reply.resumeWithException(
                IllegalArgumentException("Pass the ID of one of the last utterances"))
        }
    }

    suspend fun speak(
        context: ExactModuleContext, input: String, lang: String, rate: Double?
    ): SpeechUtteranceInfo {
        check(!closed)
        val app = checkNotNull(context.androidContext).applicationContext
        require(input.isNotEmpty() && lang.isNotEmpty())
        require((rate ?: 1.0) in 0.1..10.0) { "Choose a rate from 0.1 to 10" }
        stop()
        if (engine == null) {
            val status = suspendCoroutine<Int> { reply ->
                engine = TextToSpeech(app) { result ->
                    main.post {
                        if (initializing === reply) {
                            initializing = null
                            reply.resume(result)
                        }
                    }
                }
                initializing = reply
                context.onStop { onMain { if (initializing === reply) stop() } }
            }
            if (status != TextToSpeech.SUCCESS || context.androidContext == null) {
                engine?.shutdown()
                engine = null
                error("Speech engine unavailable")
            }
        }
        val voice = checkNotNull(engine)
        check(voice.setOnUtteranceProgressListener(this) == TextToSpeech.SUCCESS)
        check(voice.setLanguage(Locale.forLanguageTag(lang)) >= 0) { "Speech language unavailable" }
        // The engine keeps the last rate, so every request sets it. It takes the place of the rate
        // that the person chose in the settings, so start from that one. Zero is refused.
        val normal = Settings.Secure.getInt(app.contentResolver, Settings.Secure.TTS_DEFAULT_RATE, 100)
        val pace = maxOf(0.1, normal / 100.0 * (rate ?: 1.0))
        check(voice.setSpeechRate(pace.toFloat()) == TextToSpeech.SUCCESS)
        val id = UUID.randomUUID().toString()
        checkNotNull(context.androidContext) { "Speech request retired" }
        check(voice.speak(input, TextToSpeech.QUEUE_FLUSH, null, id) == TextToSpeech.SUCCESS)
        text = input
        state = idle.copy(utterance = id)
        return SpeechUtteranceInfo(id)
    }

    override fun onRangeStart(id: String, start: Int, end: Int, frame: Int) {
        main.post {
            if (id == state.utterance && start >= 0 && end > start && end <= text.length &&
                !text[start].isLowSurrogate() && (end == text.length || !text[end].isLowSurrogate())) {
                state = SpeechSynthesisState(utterance = id, charIndex = start.toDouble(), charLength = (end - start).toDouble())
            }
        }
    }

    // The names of the errors are those of the Web Speech API.
    override fun onStart(id: String) { main.post { if (state.utterance == id) began = true } }
    override fun onDone(id: String) = ended(id, null)
    override fun onStop(id: String, interrupted: Boolean) =
        ended(id, if (interrupted) "interrupted" else "canceled")
    override fun onError(id: String) = ended(id, "synthesis-failed")
    override fun onError(id: String, code: Int) = ended(id, when (code) {
        TextToSpeech.ERROR_NETWORK, TextToSpeech.ERROR_NETWORK_TIMEOUT -> "network"
        TextToSpeech.ERROR_NOT_INSTALLED_YET -> "voice-unavailable"
        else -> "synthesis-failed"
    })

    private fun ended(id: String, error: String?) {
        main.post { if (state.utterance == id) finish(error) }
    }

    private fun finish(error: String?) {
        val end = SpeechSynthesisEnd(utterance = state.utterance, error = error)
        if (ends.size == 32) ends.removeFirst()
        ends.addLast(end)
        text = ""
        began = false
        state = idle
        val callers = waiting.toList()
        waiting.clear()
        callers.forEach { it.resume(end) }
    }

    fun stop() {
        val pending = initializing
        if (pending != null) {
            initializing = null
            engine?.shutdown()
            engine = null
            pending.resume(TextToSpeech.ERROR)
        } else if (state !== idle) {
            finish(if (began) "interrupted" else "canceled")
            engine?.stop()
        }
    }

    override fun close() = onMain {
        closed = true
        readers.toList().forEach(::remove)
        stop()
        engine?.shutdown()
        engine = null
    }
}
