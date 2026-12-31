package exact.android

import android.app.Activity
import com.google.android.gms.tasks.TaskCompletionSource
import com.google.android.play.agesignals.*
import com.google.android.play.agesignals.testing.FakeAgeSignalsManager
import com.google.android.play.agesignals.model.ApplicableAgeFeature
import com.google.android.play.agesignals.model.AgeSignalsStatus as Access
import com.google.android.play.agesignals.model.SignificantChangeStatus as Change
import exact.android.app.Answer
import exact.android.app.Arguments
import exact.android.app.GeneratedLocalCalls
import exact.modules.exact_age_range.playFailure
import kotlin.coroutines.*

fun main() {
    check(GeneratedLocalCalls().presentation("local/@exact/age-range", "requestPlayAgeSignals") != null)
    val activity = Activity()
    val context = ExactModuleContext(androidContext = activity)
    val fake = activity.manager
    fun send(status: String, lower: Long? = null, upper: Long? = null, approval: String? = null, mandatory: Boolean = false) {
        val arguments = Answer().apply {
            list(listOf(Unit), 1) { record(1) { boolean(mandatory) } }
        }.finish()
        val replies = mutableListOf<Result<ByteArray>>()
        val call = suspend {
            GeneratedLocalCalls().invoke(context, "local/@exact/age-range", "requestPlayAgeSignals", arguments) {
                _, _, _, _ -> error("view")
            }
        }
        call.startCoroutine(Continuation(EmptyCoroutineContext) { replies.add(it) })
        Arguments(replies.single().getOrThrow()).run {
            record(4) {
                check(option(::integer) == lower)
                check(option(::text) == approval)
                check(text() == status)
                check(option(::integer) == upper)
            }
            end()
        }
    }
    fake.setNextApplicableAgeFeaturesResult(ApplicableAgeFeaturesResult.builder().setFeatures(emptySet()).build())
    send("notRequired", mandatory = true)
    fun access(code: Int) {
        fake.setNextAgeSignalsAccessResult(AgeSignalsAccessResult.builder().setAgeSignalsStatus(code).build())
    }
    access(Access.NOT_SHARED)
    send("notShared")
    access(Access.VERIFICATION_REQUIRED)
    send("verificationRequired")
    access(Access.SHARED)
    fake.setNextAgeSignalsResult(AgeSignalsResult.builder().build())
    send("unknown")
    fake.setNextAgeSignalsResult(AgeSignalsResult.builder().setAgeLower(18).build())
    val required = ApplicableAgeFeaturesResult.builder().setFeatures(setOf(ApplicableAgeFeature.MANDATORY_SHARING)).build()
    fake.setNextApplicableAgeFeaturesResult(required)
    send("shared", 18, mandatory = true)
    for ((code, name) in listOf(Change.APPROVED to "approved", Change.PENDING to "pending", Change.DECLINED to "declined")) {
        fake.setNextAgeSignalsResult(AgeSignalsResult.builder().setAgeLower(13).setAgeUpper(15)
            .setSignificantChangeStatus(code).build())
        send("shared", 13, 15, name)
    }
    for ((code, name) in mapOf(
        -1 to "unavailable", -2 to "playStoreMissing", -3 to "networkError",
        -4 to "playServicesMissing", -6 to "playStoreOutdated", -7 to "playServicesOutdated", -100 to "failed",
    )) check(playFailure(code).status == name)

    val pending = TaskCompletionSource<ApplicableAgeFeaturesResult>()
    val delayed = object : FakeAgeSignalsManager() {
        override fun getApplicableAgeFeatures(request: ApplicableAgeFeaturesRequest) = pending.task
        override fun requestAgeSignalsAccess(request: AgeSignalsAccessRequest) = error("Retired call presented")
    }
    lateinit var cleanup: () -> Unit
    val retired = ExactModuleContext(androidContext = Activity(delayed), postMainHook = { cleanup = it })
    val failures = mutableListOf<Throwable?>()
    val call = suspend { exact.modules.exact_age_range.requestPlayAgeSignals(retired, true) }
    call.startCoroutine(Continuation(EmptyCoroutineContext) { failures.add(it.exceptionOrNull()) })
    retired.retire()
    pending.setResult(required)
    cleanup()
    check(failures.single() is java.util.concurrent.CancellationException)
}

internal typealias CommandTargets = Map<Pair<String, String>, Pair<Any, (String, Map<String, Any?>) -> Any?>>

internal interface OwnerGate {
    fun post(block: Runnable): Boolean
}
