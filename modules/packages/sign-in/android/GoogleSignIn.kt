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
    val manager = if (Build.VERSION.SDK_INT < 34) null else activity.getSystemService(CredentialManager::class.java)
    manager ?: throw ExactCallFailure("Unavailable", "Google sign-in needs Android 14 or later with Credential Manager")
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
    return credential(ask(context, activity, manager, request), hashed)
}

/** Everything here runs on the main thread, so a call gets one reply. */
private suspend fun ask(
    context: ExactModuleContext, activity: Activity, manager: CredentialManager, request: GetCredentialRequest,
): GetCredentialResponse = suspendCoroutine { continuation ->
    var waiting: Continuation<GetCredentialResponse>? = continuation
    fun finish(result: Result<GetCredentialResponse>) {
        val reply = waiting ?: return
        waiting = null
        reply.resumeWith(result)
    }
    val signal = CancellationSignal()
    // Credential Manager need not answer a cancelled request.
    context.onStop {
        signal.cancel()
        finish(Result.failure(ExactCallFailure("Cancelled", "The sign-in was cancelled")))
    }
    val receiver = object : OutcomeReceiver<GetCredentialResponse, GetCredentialException> {
        override fun onResult(result: GetCredentialResponse) = finish(Result.success(result))
        override fun onError(error: GetCredentialException) = finish(Result.failure(failure(error)))
    }
    // A call retired before this ran has its reply already.
    if (waiting != null) {
        runCatching { manager.getCredential(activity, request, signal, activity.mainExecutor, receiver) }
            .onFailure { finish(Result.failure(it)) }
    }
}

private fun failure(error: GetCredentialException) = when (error.type) {
    GetCredentialException.TYPE_USER_CANCELED -> ExactCallFailure("Cancelled", "The sign-in was cancelled", error)
    GetCredentialException.TYPE_NO_CREDENTIAL ->
        ExactCallFailure("AccountUnavailable", "No Google account on this device can sign in to the app", error)
    else -> ExactCallFailure("SignInFailed", "Google sign-in failed. Try again", error)
}

/** The server verifies the signature. This refuses a token that answers another request. */
private fun credential(response: GetCredentialResponse, hashed: String): SignInCredential {
    val token = response.credential.data.getString("$GOOGLE.BUNDLE_KEY_ID_TOKEN").orEmpty()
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
