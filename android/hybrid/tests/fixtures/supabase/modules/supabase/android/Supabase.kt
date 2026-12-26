package exact.local.supabase

import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.URL
import javax.net.ssl.HttpsURLConnection
import org.json.JSONObject

internal class Body(val type: String, val size: Long, val writeTo: (OutputStream) -> Unit)

internal fun json(text: String): Body {
    val bytes = text.encodeToByteArray()
    return Body("application/json", bytes.size.toLong()) { it.write(bytes) }
}

private const val REPLY_LIMIT = 4 shl 20

internal class Supabase(project: String, private val key: String) : Service {
    private val origin = "https://$project.supabase.co"

    init {
        require(project.matches(Regex("[a-z0-9]+")) && key.startsWith("sb_publishable_"))
    }

    override fun authenticate(refresh: String?, started: Long): Tokens {
        val response = if (refresh == null) {
            send("POST", "/auth/v1/signup", null, json("""{"data":{}}"""))
        } else {
            val body = JSONObject().put("refresh_token", refresh)
            send("POST", "/auth/v1/token?grant_type=refresh_token", null, json(body.toString()))
        }
        val reply = JSONObject(response)
        val user = reply.getJSONObject("user")
        check(user.get("is_anonymous") == true)
        val expires = if (reply.isNull("expires_at")) {
            val lifetime = reply.getLong("expires_in")
            require(lifetime > 0)
            Math.addExact(started, lifetime)
        } else {
            reply.getLong("expires_at")
        }
        return Tokens(
            user.get("id") as String,
            reply.get("access_token") as String,
            reply.get("refresh_token") as String,
            expires,
        )
    }

    override fun revoke(access: String) {
        send("POST", "/auth/v1/logout?scope=local", access, json("{}"))
    }

    /** Send once and return the reply's text. A status outside 200 to 299 fails. */
    fun send(
        method: String,
        path: String,
        access: String?,
        body: Body?,
        headers: Map<String, String?> = emptyMap(),
        wait: Int = 10_000,
    ): String {
        val connection = URL(origin + path).openConnection() as HttpsURLConnection
        try {
            connection.instanceFollowRedirects = false
            connection.connectTimeout = 10_000
            connection.readTimeout = wait
            connection.useCaches = false
            connection.requestMethod = method
            connection.setRequestProperty("apikey", key)
            if (access != null) connection.setRequestProperty("Authorization", "Bearer $access")
            for ((name, value) in headers) if (value != null) connection.setRequestProperty(name, value)
            if (body != null) {
                connection.doOutput = true
                connection.setRequestProperty("Content-Type", body.type)
                connection.setFixedLengthStreamingMode(body.size)
                connection.outputStream.use(body.writeTo)
            }
            val status = connection.responseCode
            if (status !in 200..299) throw IOException("Supabase returned HTTP $status")
            return connection.inputStream.use(::text)
        } finally {
            connection.disconnect()
        }
    }

    private fun text(input: InputStream): String {
        val bytes = ByteArrayOutputStream()
        val buffer = ByteArray(64 * 1024)
        while (true) {
            val count = input.read(buffer)
            if (count < 0) return bytes.toByteArray().decodeToString(throwOnInvalidSequence = true)
            if (bytes.size() + count > REPLY_LIMIT) throw IOException("The reply is larger than 4 MiB")
            bytes.write(buffer, 0, count)
        }
    }
}
