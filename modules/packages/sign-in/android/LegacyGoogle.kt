package exact.modules.exact_sign_in

import android.app.Activity
import android.os.Bundle
import android.os.CancellationSignal
import androidx.credentials.CredentialManager
import androidx.credentials.CredentialManagerCallback
import androidx.credentials.GetCredentialRequest
import androidx.credentials.GetCredentialResponse
import androidx.credentials.exceptions.GetCredentialCancellationException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.exceptions.GetCredentialProviderConfigurationException
import androidx.credentials.exceptions.GetCredentialUnsupportedException
import androidx.credentials.exceptions.NoCredentialException
import com.google.android.libraries.identity.googleid.GetSignInWithGoogleOption
import exact.android.ExactCallFailure

internal fun legacyGoogle(
    activity: Activity, hashed: String, signal: CancellationSignal, reply: GoogleReply,
) {
    val option = GetSignInWithGoogleOption.Builder(SERVER_CLIENT_ID).setNonce(hashed).build()
    val request = GetCredentialRequest(listOf(option))
    val callback = object : CredentialManagerCallback<GetCredentialResponse, GetCredentialException> {
        override fun onResult(result: GetCredentialResponse) = reply.finish(Result.success(result.credential.data))
        override fun onError(e: GetCredentialException) {
            val failure = when (e) {
                is GetCredentialCancellationException -> cancelled(e)
                is NoCredentialException -> noAccount(e)
                is GetCredentialProviderConfigurationException, is GetCredentialUnsupportedException ->
                    ExactCallFailure("Unavailable", "Google sign-in needs Google Play services", e)
                else -> signInFailed(e)
            }
            reply.finish(Result.failure(failure))
        }
    }
    CredentialManager.create(activity).getCredentialAsync(activity, request, signal, activity.mainExecutor, callback)
}
