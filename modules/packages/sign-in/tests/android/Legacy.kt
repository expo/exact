package androidx.credentials

import android.content.Context
import android.os.Bundle
import android.os.CancellationSignal
import androidx.credentials.exceptions.GetCredentialException
import com.google.android.libraries.identity.googleid.GetSignInWithGoogleOption
import java.util.concurrent.Executor

class Credential(val data: Bundle)
class GetCredentialResponse(val credential: Credential)
class GetCredentialRequest(val credentialOptions: List<GetSignInWithGoogleOption>)

interface CredentialManagerCallback<T, E> {
    fun onResult(result: T)
    fun onError(e: E)
}

class CredentialManager {
    companion object {
        fun create(context: Context) = context.updates
    }

    lateinit var option: GetSignInWithGoogleOption
    lateinit var signal: CancellationSignal
    lateinit var reply: CredentialManagerCallback<GetCredentialResponse, GetCredentialException>

    fun getCredentialAsync(
        context: Context, request: GetCredentialRequest, signal: CancellationSignal, executor: Executor,
        callback: CredentialManagerCallback<GetCredentialResponse, GetCredentialException>,
    ) {
        check(context.updates === this)
        option = request.credentialOptions.single()
        this.signal = signal
        reply = callback
    }
}
