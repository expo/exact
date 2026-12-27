package exact.android

import android.app.Activity
import android.os.Build
import androidx.credentials.exceptions.publickeycredential.*
import exact.android.app.Answer
import exact.android.app.Arguments
import exact.android.app.GeneratedLocalCalls
import org.json.JSONObject
import kotlin.coroutines.*

fun main() {
    val activity = Activity()
    val context = ExactModuleContext(androidContext = activity)
    fun send(displayName: String? = "New name", userId: String = "AQID", rpId: String = "example.org"): String {
        val arguments = Answer().apply {
            list(listOf(Unit), 1) {
                record(4) {
                    option(displayName, ::text)
                    text("new-login")
                    text(rpId)
                    text(userId)
                }
            }
        }.finish()
        val replies = mutableListOf<Result<ByteArray>>()
        val send = suspend {
            GeneratedLocalCalls().invoke(context, "local/@exact/passkeys", "signalCurrentUserDetails", arguments) {
                _, _, _, _ -> error("view")
            }
        }
        send.startCoroutine(Continuation(EmptyCoroutineContext) { replies.add(it) })
        return Arguments(replies.single().getOrThrow()).run { record(1) { text() } }
    }
    Build.VERSION.SDK_INT = 33
    check(send() == "unknown")
    Build.VERSION.SDK_INT = 34
    check(send(null) == "unknown" && activity.updates.sent.isEmpty())
    check(send() == "submitted")
    val json = JSONObject(activity.updates.sent.single())
    check(json.getString("rpId") == "example.org" && json.getString("userId") == "AQID")
    check(json.getString("name") == "new-login" && json.getString("displayName") == "New name")
    check(send(userId = "A") == "refused")
    check(send(rpId = "") == "refused")
    check(activity.updates.sent.size == 1)
    activity.updates.failure = SignalCredentialSecurityException()
    check(send() == "refused")
    activity.updates.failure = SignalCredentialRateLimitExceededException(1000)
    check(send() == "refused")
    activity.updates.failure = SignalCredentialStateProviderConfigurationException()
    check(send() == "unknown")
    activity.updates.failure = SignalCredentialUnknownException()
    check(send() == "unknown")
}
