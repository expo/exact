package androidx.credentials

import android.content.Context
import androidx.credentials.exceptions.publickeycredential.SignalCredentialStateException

class SignalCurrentUserDetailsRequest(val json: String) {
    init {
        java.util.Base64.getUrlDecoder().decode(org.json.JSONObject(json).getString("userId"))
    }
}

class CredentialManager {
    val sent = mutableListOf<String>()
    var failure: SignalCredentialStateException? = null

    companion object {
        fun create(context: Context) = context.updates
    }

    suspend fun signalCredentialState(request: SignalCurrentUserDetailsRequest) {
        failure?.let { throw it }
        sent.add(request.json)
    }
}
