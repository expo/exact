package exact.android

import android.app.Activity
import android.credentials.Credential
import android.credentials.GetCredentialException
import android.credentials.GetCredentialResponse
import android.os.Build
import android.os.Bundle
import androidx.credentials.exceptions.*
import exact.android.app.Answer
import exact.android.app.Arguments
import exact.android.app.GeneratedLocalCalls
import java.util.Base64
import kotlin.coroutines.*

internal typealias CommandTargets = Map<Pair<String, String>, Pair<Any, (String, Map<String, Any?>) -> Any?>>

internal interface OwnerGate {
    fun post(block: Runnable): Boolean
}

private const val ID = "local/@exact/sign-in"
private const val GOOGLE = "com.google.android.libraries.identity.googleid"

private const val NONCE = "0123456789abcdef0123456789abcdef"
// printf %s 0123456789abcdef0123456789abcdef | shasum -a 256
private const val HASHED = "3eb1bd439947eb762998e566ccc2e099c791118b2f40579cc4f7da2b5061b7f9"

private class Session(val android: Activity = Activity(), nonce: String = NONCE) {
    val context = ExactModuleContext(androidContext = android)
    val manager get() = checkNotNull(android.credentials)
    val replies = mutableListOf<Result<ByteArray>>()

    init {
        val arguments = Answer().apply { list(listOf(nonce), 1) { record(1) { text(it) } } }.finish()
        val invoke = suspend {
            GeneratedLocalCalls().invoke(context, ID, "signInWithGoogle", arguments) { _, _, _, _ -> error("view") }
        }
        invoke.startCoroutine(Continuation(EmptyCoroutineContext) { replies.add(it) })
    }

    fun answer(token: String?) = apply {
        val data = Bundle().apply { putString("$GOOGLE.BUNDLE_KEY_ID_TOKEN", token) }
        if (Build.VERSION.SDK_INT < 34) {
            android.updates.reply.onResult(androidx.credentials.GetCredentialResponse(androidx.credentials.Credential(data)))
        } else {
            manager.onGet.onResult(GetCredentialResponse(Credential(data)))
        }
    }

    fun code() = (replies.single().exceptionOrNull() as ExactCallFailure).code
}

private fun token(claims: String) =
    "e30." + Base64.getUrlEncoder().withoutPadding().encodeToString(claims.toByteArray()) + ".c2ln"

private fun request() {
    val request = checkNotNull(Session().manager.asked)
    val option = request.options.single()
    check(request.metadata.values.isEmpty())
    check(option.type == "$GOOGLE.TYPE_GOOGLE_ID_TOKEN_CREDENTIAL" && option.system)
    check(option.query.values == option.data.values)
    // What GetSignInWithGoogleOption(serverClientId, nonce, null) of googleid 1.2.1 writes.
    check(option.data.values == mapOf<String, Any?>(
        "$GOOGLE.siwg.BUNDLE_KEY_SERVER_CLIENT_ID" to "1234-server.apps.googleusercontent.com",
        "$GOOGLE.siwg.BUNDLE_KEY_NONCE" to HASHED,
        "$GOOGLE.siwg.BUNDLE_KEY_HOSTED_DOMAIN_FILTER" to null,
        "$GOOGLE.siwg.BUNDLE_KEY_AUTO_SELECT_ENABLED" to true,
        "$GOOGLE.BUNDLE_KEY_GOOGLE_ID_TOKEN_SUBTYPE" to "$GOOGLE.TYPE_GOOGLE_ID_TOKEN_SIWG_CREDENTIAL",
        "androidx.credentials.BUNDLE_KEY_IS_AUTO_SELECT_ALLOWED" to true,
        "androidx.credentials.BUNDLE_KEY_TYPE_PRIORITY_VALUE" to 2000,
    )) { option.data }
}

private fun answers() {
    val good = token("""{"sub":"1077","nonce":"$HASHED"}""")
    val reply = Session().answer(good).replies.single().getOrThrow()
    Arguments(reply).run {
        record(6) {
            check(option(::text) == null && option(::text) == null && option(::text) == null)
            check(text() == good && text() == "google" && text() == "1077")
        }
        end()
    }
    // A token for the nonce itself, or for another sign-in, does not answer this one.
    for (nonce in listOf("\"$NONCE\"", "null", "7")) {
        check(Session().answer(token("""{"sub":"1077","nonce":$nonce}""")).code() == "NonceMismatch") { nonce }
    }
    check(Session().answer(token("""{"sub":"1077"}""")).code() == "NonceMismatch")
    for (bad in listOf(null, "", "a.b", "a.b.c.d", "e30.%.c2ln", token("no JSON"), token("""{"nonce":"$HASHED"}"""), token("""{"sub":"","nonce":"$HASHED"}"""))) {
        check(Session().answer(bad).code() == "InvalidCredential") { bad ?: "no token" }
    }
}

private fun endings() {
    for ((type, code) in listOf(
        GetCredentialException.TYPE_USER_CANCELED to "Cancelled",
        GetCredentialException.TYPE_NO_CREDENTIAL to "AccountUnavailable",
        GetCredentialException.TYPE_INTERRUPTED to "SignInFailed",
        GetCredentialException.TYPE_UNKNOWN to "SignInFailed",
        "private" to "SignInFailed",
    )) {
        val session = Session()
        session.manager.onGet.onError(GetCredentialException(type, "ada@example.org"))
        check(session.code() == code) { type }
        val failure = session.replies.single().exceptionOrNull() as ExactCallFailure
        check("ada" !in failure.reason) { "the reason repeats the text of a library" }
    }
    for (nonce in listOf("short", "n".repeat(257))) {
        val session = Session(nonce = nonce)
        check(session.code() == "InvalidNonce" && session.manager.asked == null)
    }
}

private fun closing() {
    val session = Session()
    val signal = if (Build.VERSION.SDK_INT < 34) session.android.updates.signal else session.manager.signal
    check(session.replies.isEmpty() && !signal.isCanceled)
    session.context.close()
    check(signal.isCanceled && session.code() == "Cancelled")
    session.answer(token("""{"sub":"1077","nonce":"$HASHED"}"""))
    check(session.code() == "Cancelled") { "a closed call replied twice" }
}

private fun support() {
    check(Session(Activity().apply { credentials = null }).code() == "Unavailable")
    Build.VERSION.SDK_INT = 33
    val old = Session()
    check(old.code() == "Unavailable" && old.manager.asked == null)
    Build.VERSION.SDK_INT = 34
}

fun main() {
    check(GeneratedLocalCalls().presentation(ID, "signInWithGoogle") == emptySet<String>()) { "a sheet needs a press" }
    request()
    answers()
    endings()
    closing()
    support()
}

object LegacyGoogleTest {
    @JvmStatic fun main(args: Array<String>) {
        request()
        for (api in 29..33) {
            Build.VERSION.SDK_INT = api
            val session = Session()
            check(session.replies.isEmpty()) { "API $api returned ${session.code()} before opening the sheet" }
            check(session.manager.asked == null)
            val option = session.android.updates.option
            check(option.client == "1234-server.apps.googleusercontent.com" && option.nonce == HASHED)
            answers()
            closing()
            for ((error, code) in listOf(
                GetCredentialCancellationException() to "Cancelled",
                NoCredentialException() to "AccountUnavailable",
                GetCredentialProviderConfigurationException() to "Unavailable",
                GetCredentialUnsupportedException() to "Unavailable",
            )) {
                val call = Session()
                call.android.updates.reply.onError(error)
                check(call.code() == code)
            }
        }
    }
}
