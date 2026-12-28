package exact.android

import android.app.Activity
import com.google.mlkit.genai.common.FeatureStatus
import com.google.mlkit.genai.prompt.Generation
import exact.modules.exact_language_model.*
import kotlin.coroutines.*

fun main() {
    val activity = Activity()
    val calls = LocalCalls(activity)
    fun read(code: Int, name: String, reason: String?) {
        Generation.status = code
        val context = ExactModuleContext(activity)
        val call = suspend { availability(context) }
        var result: LanguageModelAvailability? = null
        call.startCoroutine(Continuation(EmptyCoroutineContext) { result = it.getOrThrow() })
        check(result == LanguageModelAvailability(name, reason, false))
        check(Generation.open == 0)
    }
    fun ask(prompt: String, state: String, vararg partial: String, stop: (ExactModuleContext) -> Unit = {}) {
        val context = ExactModuleContext(activity, session = calls.moduleContext)
        val samples = mutableListOf<LanguageModelResponse>()
        var result: LanguageModelResponse? = null
        val call = suspend { promptStreaming(context, "Briefly", prompt) { samples.add(it) } }
        call.startCoroutine(Continuation(EmptyCoroutineContext) { result = it.getOrThrow() })
        stop(context)
        check(Generation.open == 0 && activity.observer == null)
        check(samples == partial.map { LanguageModelResponse("generating", it) }) { samples }
        check(result == LanguageModelResponse(state, partial.lastOrNull() ?: "")) { "$result" }
    }
    read(FeatureStatus.UNAVAILABLE, "unavailable", "device-not-eligible")
    read(FeatureStatus.DOWNLOADABLE, "downloadable", "model-not-ready")
    read(FeatureStatus.DOWNLOADING, "downloading", "model-not-ready")
    calls.stopCalls(false)
    ask("before resume", "aborted")
    calls.resumeCalls()
    ask("blocked", "unavailable")
    read(FeatureStatus.AVAILABLE, "available", null)
    ask("finish", "complete", "First", "First second")
    ask("fail", "failed", "First")
    ask("limit", "failed", "First")
    ask("wait", "aborted", "First") { it.close() }
    ask("wait", "aborted", "First") { activity.observer!!.onActivityPaused(activity) }
    Generation.separate = false
    ask("finish", "complete", "First", "First second")
    activity.focused = false
    ask("finish", "complete", "First", "First second")
    calls.pauseCalls()
    activity.focused = true
    ask("paused", "aborted")
    calls.closeCalls()
}
