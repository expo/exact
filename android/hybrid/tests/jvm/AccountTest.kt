package exact.android.account

import exact.android.*
import java.io.IOException
import java.net.URI
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executor

private const val api = "https://example.org"
private const val name = "auth.access_token"
private const val EXACT_LOCAL_CALLS = true
private const val SOURCE_PICTURES = false
private const val ROOT_SETTINGS = true
private fun readPicture(id: Long) = null
private class ExactModuleContext {
    var now = 100L
    var seconds = 2L
    var subject = "different"
}

private class JSONObject(private vararg val fields: Pair<String, Any>) {
    fun opt(key: String) = fields.firstOrNull { it.first == key }?.second
    fun get(key: String) = checkNotNull(opt(key))
    fun has(key: String) = opt(key) != null
    fun getLong(key: String) = get(key) as Long
    fun getString(key: String) = get(key) as String
}

private fun Account.read(url: String, body: String?, bearer: String?): JSONObject {
    if (url == "token") return JSONObject("sub" to "reader", "access_token" to "demo",
        "token_type" to "Bearer", "expires_in" to provider.seconds)
    check(url == "profile" && bearer == "demo")
    return JSONObject("sub" to provider.subject)
}

private class Preloads(rewrite: String) {
    private val cache = ExactPreloadCache { rewrite.byteInputStream() }
    fun rewriteOrigin(url: String) = cache.rewriteOrigin(url)
    fun take(method: String, url: String, headers: List<Pair<String, String>>,
        body: ByteArray): CompletableFuture<HttpReply>? {
        check(headers.none { it.second.startsWith('\u0000') }) { "preload lookup" }
        return cache.take(method, url, headers, body)
    }
}

private class ExactActivity(val localCalls: Account, rewrite: String) : HttpBackend {
    val owner = Executor { it.run() }
    val sessionHandle = 1L
    val preloadCache = Preloads(rewrite)
    val httpCoordinator = OwnerHttpCoordinator(HttpTransport({ this }, false),
        { error(it) }, { _, _ -> error("unexpected reply") }, { _, _, _ -> error("unexpected failure") })
    val Native get() = this
    val sent = mutableListOf<Pair<String, List<Pair<String, String>>>>()
    val failures = mutableListOf<Int>()
    val keptStore get() = this
    var writeSettings: (() -> Unit)? = null
    fun execute(block: () -> Unit): Boolean {
        writeSettings = block
        return true
    }
    fun flushSettings() = check(sent.isEmpty()) { "settings first" }
    fun nowMs() = localCalls.provider.now
    fun drainOwner() = Unit
    fun failHttp(handle: Long, id: Long, kind: Int, message: String, at: Long) {
        failures.add(kind)
    }

    override fun execute(method: String, url: String, headers: List<Pair<String, String>>,
        body: ByteArray, maxBytes: Int, priority: Int, onDone: (HttpReply) -> Unit): HttpCallHandle {
        sent.add(url to headers)
        return object : HttpCallHandle { override fun cancel() = Unit }
    }
}

suspend fun main() {
    val provider = ExactModuleContext()
    val account = Account(provider, "issuer", "", "token", "profile", "", "", "", name, "$api/books") { _, result ->
        result.code.toByteArray()
    }
    fun request(case: String, allowed: Boolean, url: String = "$api/me",
        rewrite: String = "", value: String = "\u0000$name") {
        val host = ExactActivity(account, rewrite)
        val extra = "Accept" to "application/json"
        val headers = listOf(extra, "Authorization" to value)
        host.dispatchHttp(DecodedHttpRequest(1, "GET", url, headers, byteArrayOf(), 0))
        if (allowed) {
            val expected = listOf(extra, "Authorization" to "Bearer demo")
            check(host.sent == listOf(url to expected) && host.failures.isEmpty()) { case }
        } else {
            check(host.sent.isEmpty() && host.failures == listOf(HTTP_FAIL_REFUSED)) { case }
        }
    }
    for (aborted in listOf(false, true)) {
        val host = ExactActivity(account, "")
        host.dispatchHttp(DecodedHttpRequest(1, "POST", "$api/say", emptyList(), byteArrayOf(), 0))
        check(host.sent.isEmpty()) { "settings first" }
        if (aborted) check(host.httpCoordinator.abortOnOwner(1))
        checkNotNull(host.writeSettings)()
        check(host.sent.size == if (aborted) 0 else 1) { "aborted: $aborted" }
    }
    suspend fun signIn() = account.reply(provider, "exactSignIn").decodeToString()
    request("missing token", false)
    check(signIn() == "invalid_userinfo") { "subject mismatch" }
    request("unconfirmed token", false)
    provider.subject = "reader"
    check(signIn() == "signed_in")
    request("literal placeholder", false, value = "Bearer {secret:$name}")
    request("substitution", true)
    request("stale seal", false, value = "Bearer \u0001old\u0001")
    request("wrong name", false, value = "\u0000other")
    request("other origin", false, url = "https://example.org:444/me")
    request("rewritten origin", false, rewrite = "$api\nhttps://other.example")
    provider.now += 1999
    request("before expiry", true)
    provider.now++
    request("expired token", false)
    check(signIn() == "signed_in")
    check(account.reply(provider, "exactSignOut").decodeToString() == "signed_out")
    request("signed out", false)
    check(signIn() == "signed_in")
    request("uppercase scheme", true, url = "HTTPS://EXAMPLE.ORG:443/me")
    provider.seconds = Long.MAX_VALUE
    check(signIn() == "signed_in") { "long lifetime" }
    request("long lifetime", true)
}
