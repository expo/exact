package exact.android

import java.io.IOException

/** Bound to the login that opened the socket. Read the token again after DNS and TLS. */
internal class SocketGrant(
    val value: () -> String?,
    val refresh: (ready: () -> Unit) -> Unit,
) {
    private var token: String? = null

    fun header(): String? {
        val bearer = value() ?: return null
        token = bearer.removePrefix("Bearer ")
        return bearer
    }

    fun checkEcho(text: String) {
        if (text.contains(token ?: return)) throw IOException("The server echoed a credential")
    }

    fun checkEcho(bytes: ByteArray, start: Int = 0, size: Int = bytes.size) {
        // A bearer is ASCII and can also come back in a binary message.
        checkEcho(String(bytes, start, size, Charsets.ISO_8859_1))
    }
}
