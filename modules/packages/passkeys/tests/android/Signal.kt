package androidx.credentials

import android.content.Context
import androidx.credentials.exceptions.publickeycredential.SignalCredentialStateException

class SignalCurrentUserDetailsRequest(val json: String)

class CredentialManager {
    val sent = mutableListOf<String>()
    var available = true

    companion object {
        fun create(context: Context) = context.updates
    }

    suspend fun signalCredentialState(request: SignalCurrentUserDetailsRequest) {
        if (!available) throw SignalCredentialStateException()
        sent.add(request.json)
    }
}
