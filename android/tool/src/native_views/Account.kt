package exact.android.app

import android.app.Activity
import android.content.Intent
import android.net.Uri
import exact.android.ExactModuleContext
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.URI
import java.net.URL
import java.net.URLEncoder
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import javax.net.ssl.HttpsURLConnection
import kotlin.coroutines.suspendCoroutine
import org.json.JSONObject

/** Credentials stay in the activity and never enter an answer. */
internal class Login(
    val subject: String = "",
    private val bearer: String? = null,
    private val expires: Long = Long.MAX_VALUE,
) {
    fun authorization(resource: String, destination: String, now: Long): String? {
        if (bearer == null || now >= expires) return null
        fun origin(url: String): Pair<String, Int>? {
            val uri = try { URI(url) } catch (_: java.net.URISyntaxException) { return null }
            if (!uri.scheme.equals("https", true) || uri.rawUserInfo != null) return null
            val host = uri.host ?: return null
            val port = if (uri.port == -1) 443 else uri.port
            if (port !in 1..65535) return null
            return host.lowercase() to port
        }
        val allowed = origin(resource) ?: return null
        return if (allowed == origin(destination)) "Bearer $bearer" else null
    }
}

internal class Account(
    private val issuer: String,
    private val authorization: String,
    private val token: String,
    private val userInfo: String,
    private val client: String,
    private val callback: String,
    private val scope: String,
    private val secret: String,
    private val resource: String,
    private val encode: (String, ResultFields) -> ByteArray,
) {
    internal class ResultFields(val subject: String, val code: String) {
        val state = if (subject.isEmpty()) "signed-out" else "signed-in"
        val error = ""
        val ok = code == "signed_in" || code == "signed_out"
        val retryable = !ok && code != "invalid_userinfo"
        val message = when (code) {
            "cancelled" -> "Sign-in was cancelled or the browser does not support Auth Tab."
            "invalid_userinfo" -> "Check that UserInfo accepts the API token and returns a matching subject."
            "userinfo_unavailable" -> "Check the UserInfo connection and try again."
            "sign_in_failed" -> "Sign-in failed. Check the issuer, callback and token endpoint."
            else -> ""
        }
    }

    private class UserInfoFailure(val code: String) : Exception()

    private var login = Login()

    @Synchronized fun authorization(name: String, destination: String): String? {
        if (name != secret) return null
        return login.authorization(resource, destination, android.os.SystemClock.elapsedRealtime())
    }

    private var generation = 0L

    suspend fun reply(context: ExactModuleContext, operation: String): ByteArray {
        if (operation == "exactAccount") return synchronized(this) {
            encode(operation, ResultFields(login.subject, ""))
        }
        val ticket = synchronized(this) { ++generation }
        if (operation == "exactSignOut") return finish(operation, ticket, Login(), "signed_out")
        require(operation == "exactSignIn")
        return try {
            val identity = signIn(context)
            if (identity == null) finish(operation, ticket, null, "cancelled")
            else finish(operation, ticket, identity, "signed_in")
        } catch (e: UserInfoFailure) {
            finish(operation, ticket, null, e.code)
        } catch (_: Exception) {
            finish(operation, ticket, null, "sign_in_failed")
        }
    }

    @Synchronized private fun finish(operation: String, ticket: Long, identity: Login?, code: String): ByteArray {
        if (ticket != generation) return encode(operation, ResultFields("", "cancelled"))
        if (identity != null) login = identity
        return encode(operation, ResultFields(login.subject, code))
    }

    private fun base64(bytes: ByteArray) = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

    private suspend fun signIn(context: ExactModuleContext): Login? {
        val random = SecureRandom()
        val state = base64(ByteArray(32).also(random::nextBytes))
        val verifier = base64(ByteArray(32).also(random::nextBytes))
        val challenge = base64(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray()))
        val url = Uri.parse(authorization).buildUpon()
            .appendQueryParameter("client_id", client)
            .appendQueryParameter("redirect_uri", callback)
            .appendQueryParameter("response_type", "code")
            .appendQueryParameter("scope", scope)
            .appendQueryParameter("state", state)
            .appendQueryParameter("code_challenge_method", "S256")
            .appendQueryParameter("code_challenge", challenge)
            .build()
        // AuthTabIntent returns the redirect to this invocation through the activity result.
        val intent = Intent(Intent.ACTION_VIEW, url)
            .addCategory(Intent.CATEGORY_BROWSABLE)
            .putExtras(android.os.Bundle().apply {
                putBinder("android.support.customtabs.extra.SESSION", null)
            })
            .putExtra("androidx.browser.auth.extra.LAUNCH_AUTH_TAB", true)
            .putExtra("androidx.browser.auth.extra.REDIRECT_SCHEME", Uri.parse(callback).scheme)
        val result = context.present(intent)
        if (result.resultCode != Activity.RESULT_OK) return null
        val uri = requireNotNull(result.data?.data)
        require(uri.fragment == null && uri.toString().substringBefore('?') == callback)
        require(uri.getQueryParameters("state") == listOf(state) && !uri.queryParameterNames.contains("error"))
        val issuers = uri.getQueryParameters("iss")
        require(issuers.isEmpty() || issuers == listOf(issuer))
        val code = uri.getQueryParameters("code").single()
        require(code.isNotBlank())
        val form = linkedMapOf("grant_type" to "authorization_code", "code" to code,
            "client_id" to client, "redirect_uri" to callback, "code_verifier" to verifier)
        url.getQueryParameter("resource")?.let { form["resource"] = it }
        val body = form.entries.joinToString("&") { it.key + "=" + URLEncoder.encode(it.value, "UTF-8") }
        return suspendCoroutine { continuation ->
            Thread {
                continuation.resumeWith(runCatching { exchange(body) })
            }.start()
        }
    }

    private fun exchange(body: String): Login {
        val start = android.os.SystemClock.elapsedRealtime()
        val response = read(token, body, null)
        val bearer = response.get("access_token") as String
        require(bearer.matches(Regex("[A-Za-z0-9._~+/-]+=*")))
        require(response.getString("token_type").equals("Bearer", true))
        val expires = if (response.has("expires_in")) {
            val seconds = response.getLong("expires_in")
            require(seconds > 0)
            if (seconds > (Long.MAX_VALUE - start) / 1000) Long.MAX_VALUE else start + seconds * 1000
        } else Long.MAX_VALUE
        return try {
            val subject = identity(response, read(userInfo, null, bearer))
            if (resource.isEmpty()) Login(subject) else Login(subject, bearer, expires)
        } catch (_: IOException) {
            throw UserInfoFailure("userinfo_unavailable")
        } catch (_: Exception) {
            throw UserInfoFailure("invalid_userinfo")
        }
    }

    private fun identity(response: JSONObject, profile: JSONObject): String {
        val sub = profile.get("sub") as String
        require(sub.isNotBlank())
        for (key in listOf("access_token", "refresh_token", "id_token")) {
            val secret = response.opt(key) as? String
            require(secret.isNullOrEmpty() || !sub.contains(secret))
        }
        for (record in listOf(response, profile)) {
            for (key in listOf("issuer", "iss")) require(!record.has(key) || record.get(key) == issuer)
            for (key in listOf("subject", "sub")) require(!record.has(key) || record.get(key) == sub)
        }
        return sub
    }

    private fun read(url: String, body: String?, bearer: String?): JSONObject {
        val http = URL(url).openConnection() as HttpsURLConnection
        try {
            http.connectTimeout = 15000
            http.readTimeout = 15000
            http.instanceFollowRedirects = false
            http.useCaches = false
            http.setRequestProperty("Accept", "application/json")
            if (bearer != null) http.setRequestProperty("Authorization", "Bearer " + bearer)
            if (body != null) {
                http.doOutput = true
                http.setRequestProperty("Content-Type", "application/x-www-form-urlencoded")
                http.outputStream.use { it.write(body.toByteArray()) }
            }
            val status = http.responseCode
            if (status == 429 || status in 500..599) throw IOException()
            require(status == 200)
            val bytes = ByteArrayOutputStream()
            http.inputStream.use { input ->
                val chunk = ByteArray(4096)
                while (true) {
                    val n = input.read(chunk)
                    if (n < 0) break
                    require(bytes.size() + n <= 32768)
                    bytes.write(chunk, 0, n)
                }
            }
            return JSONObject(bytes.toByteArray().decodeToString(throwOnInvalidSequence = true))
        } finally {
            http.disconnect()
        }
    }
}
