package exact.modules.exact_passkeys

import android.os.Build
import androidx.credentials.CredentialManager
import androidx.credentials.SignalCurrentUserDetailsRequest
import androidx.credentials.exceptions.publickeycredential.SignalCredentialRateLimitExceededException
import androidx.credentials.exceptions.publickeycredential.SignalCredentialSecurityException
import androidx.credentials.exceptions.publickeycredential.SignalCredentialStateException
import exact.android.ExactModuleContext
import org.json.JSONObject

internal suspend fun signalCurrentUserDetails(
    context: ExactModuleContext, displayName: String?, name: String, rpId: String, userId: String,
): PasskeyUpdate {
    val app = context.androidContext
    if (Build.VERSION.SDK_INT < 34 || app == null || displayName == null) return PasskeyUpdate("unknown")
    if (rpId.isBlank()) return PasskeyUpdate("refused")
    val json = JSONObject().put("rpId", rpId).put("userId", userId)
        .put("name", name).put("displayName", displayName)
    return try {
        val request = SignalCurrentUserDetailsRequest(json.toString())
        CredentialManager.create(app).signalCredentialState(request)
        PasskeyUpdate("submitted")
    } catch (_: IllegalArgumentException) {
        // Validation errors can include the complete request.
        PasskeyUpdate("refused")
    } catch (error: SignalCredentialStateException) {
        when (error) {
            is SignalCredentialSecurityException, is SignalCredentialRateLimitExceededException -> PasskeyUpdate("refused")
            else -> PasskeyUpdate("unknown")
        }
    }
}
