package exact.modules.exact_sign_in

import android.app.Activity
import android.credentials.CredentialManager
import android.credentials.CredentialOption
import android.credentials.GetCredentialException
import android.credentials.GetCredentialRequest
import android.credentials.GetCredentialResponse
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.os.OutcomeReceiver
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import java.security.MessageDigest
import java.util.Base64
import kotlin.coroutines.Continuation
import kotlin.coroutines.suspendCoroutine
import org.json.JSONObject

// Google Play services reads the bundle that GetSignInWithGoogleOption of its googleid library writes.
// https://developer.android.com/identity/sign-in/credential-manager-siwg
private const val GOOGLE = "com.google.android.libraries.identity.googleid"
private const val BUTTON = "$GOOGLE.siwg.BUNDLE_KEY"
private const val OPTION = "androidx.credentials.BUNDLE_KEY"

/** Shows the accounts on the device, or offers to add one. */
internal suspend fun signInWithGoogle(context: ExactModuleContext, nonce: String): SignInCredential {
    val bytes = nonce.toByteArray()
    if (bytes.size !in 16..256) throw ExactCallFailure("InvalidNonce", "Pass a new nonce of 16 to 256 bytes")
    val hashed = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
    val activity = checkNotNull(context.androidContext) as Activity
    val data = suspendCoroutine { GoogleReply(it).start(context, activity, hashed) }
    return credential(data, hashed)
}

private fun platformGoogle(
    activity: Activity, hashed: String, signal: CancellationSignal, reply: GoogleReply,
) {
    val manager = activity.getSystemService(CredentialManager::class.java)
        ?: throw ExactCallFailure("Unavailable", "Google sign-in needs Credential Manager")
    val data = Bundle().apply {
        putString("${BUTTON}_SERVER_CLIENT_ID", SERVER_CLIENT_ID)
        putString("${BUTTON}_NONCE", hashed)
        putString("${BUTTON}_HOSTED_DOMAIN_FILTER", null)
        putBoolean("${BUTTON}_AUTO_SELECT_ENABLED", true)
        putString("$GOOGLE.BUNDLE_KEY_GOOGLE_ID_TOKEN_SUBTYPE", "$GOOGLE.TYPE_GOOGLE_ID_TOKEN_SIWG_CREDENTIAL")
        putBoolean("${OPTION}_IS_AUTO_SELECT_ALLOWED", true)
        putInt("${OPTION}_TYPE_PRIORITY_VALUE", 2000)
    }
    // Only the system's own provider can answer, so no other app sees the request.
    val option = CredentialOption.Builder("$GOOGLE.TYPE_GOOGLE_ID_TOKEN_CREDENTIAL", data, data)
        .setIsSystemProviderRequired(true)
        .build()
    val request = GetCredentialRequest.Builder(Bundle()).addCredentialOption(option).build()
    val receiver = object : OutcomeReceiver<GetCredentialResponse, GetCredentialException> {
        override fun onResult(result: GetCredentialResponse) = reply.finish(Result.success(result.credential.data))
        override fun onError(error: GetCredentialException) = reply.finish(Result.failure(failure(error)))
    }
    manager.getCredential(activity, request, signal, activity.mainExecutor, receiver)
}

/** The host and both providers deliver on the main thread. Only the first reply wins. */
internal class GoogleReply(private var waiting: Continuation<Bundle>?) {
    fun finish(result: Result<Bundle>) {
        val reply = waiting ?: return
        waiting = null
        reply.resumeWith(result)
    }

    fun start(context: ExactModuleContext, activity: Activity, hashed: String) {
        val signal = CancellationSignal()
        // Credential Manager need not answer a cancelled request.
        context.onStop {
            signal.cancel()
            finish(Result.failure(cancelled(null)))
        }
        if (waiting == null) return
        runCatching {
            if (Build.VERSION.SDK_INT >= 34) platformGoogle(activity, hashed, signal, this)
            else legacyGoogle(activity, hashed, signal, this)
        }.onFailure { finish(Result.failure(it)) }
    }
}

internal fun cancelled(error: Exception?) = ExactCallFailure("Cancelled", "The sign-in was cancelled", error)
internal fun noAccount(error: Exception) =
    ExactCallFailure("AccountUnavailable", "No Google account on this device can sign in to the app", error)
internal fun signInFailed(error: Exception) = ExactCallFailure("SignInFailed", "Google sign-in failed. Try again", error)

private fun failure(error: GetCredentialException) = when (error.type) {
    GetCredentialException.TYPE_USER_CANCELED -> cancelled(error)
    GetCredentialException.TYPE_NO_CREDENTIAL -> noAccount(error)
    else -> signInFailed(error)
}

/** The server verifies the signature. This refuses a token that answers another request. */
private fun credential(data: Bundle, hashed: String): SignInCredential {
    val token = data.getString("$GOOGLE.BUNDLE_KEY_ID_TOKEN").orEmpty()
    val claims = runCatching {
        val (_, payload, _) = token.split('.').also { require(it.size == 3) }
        JSONObject(String(Base64.getUrlDecoder().decode(payload)))
    }.getOrNull()
    val subject = claims?.opt("sub") as? String
    if (subject.isNullOrEmpty()) throw ExactCallFailure("InvalidCredential", "Google returned no readable identity token")
    if (claims.opt("nonce") != hashed) throw ExactCallFailure("NonceMismatch", "The identity token has another nonce")
    return SignInCredential(
        provider = "google", identityToken = token, userId = subject,
        authorizationCode = null, email = null, fullName = null,
    )
}
