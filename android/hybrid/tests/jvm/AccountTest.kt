package exact.android.account

import exact.android.*
import java.io.IOException
import java.net.URI
import java.net.URLEncoder
import java.util.concurrent.TimeUnit
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executor

private const val api = "https://example.org"
private const val name = "auth.access_token"
private const val EXACT_LOCAL_CALLS = true
private const val SOURCE_PICTURES = false
private fun readPicture(id: Long): ((HttpReply, (HttpReply) -> Unit) -> Unit)? = null
private class ExactModuleContext {
    val androidContext get() = this
    var saved = Login()
    var beforeRefresh: () -> Unit = {}
    val grants = mutableListOf<String>()
    var now = 100L
    var refresh = ""
    var seconds = 2L
    var subject = "different"
}

private class GrantStore(val context: ExactModuleContext, config: List<String>) {
    fun load() = context.saved
    fun save(login: Login) {
        context.saved = Login(login.subject, refresh = login.refresh)
    }
    fun replace(previous: Login, next: Login): Boolean {
        if (load().refresh != previous.refresh) return false
        save(next)
        return true
    }
}

private fun Account.signedOut(handle: Long, now: Long) = Unit

private class JSONObject(private vararg val fields: Pair<String, Any>) {
    fun opt(key: String) = fields.firstOrNull { it.first == key }?.second
    fun get(key: String) = checkNotNull(opt(key))
    fun has(key: String) = opt(key) != null
    fun getLong(key: String) = get(key) as Long
    fun getString(key: String) = get(key) as String
}

private fun Account.read(url: String, body: String?, bearer: String?): JSONObject {
    if (body != null && body.startsWith("grant_type=refresh_token")) {
        provider.beforeRefresh()
        provider.grants.add(body.substringAfter("&refresh_token=").substringBefore('&'))
    }
    if (url == "token") return JSONObject("sub" to "reader", "access_token" to "demo",
        "refresh_token" to provider.refresh, "token_type" to "Bearer", "expires_in" to provider.seconds)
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
    val status = CompletableFuture<Int>()
    val httpCoordinator = OwnerHttpCoordinator(HttpTransport({ this }, false),
        { error(it) }, { _, reply -> status.complete(reply.status) }, { _, _, _ -> error("unexpected failure") })
    val dispatched = CompletableFuture<Unit>()
    var reject = false
    val Native get() = this
    val sent = mutableListOf<Pair<String, List<Pair<String, String>>>>()
    val failures = mutableListOf<Int>()
    fun nowMs() = localCalls.provider.now
    fun drainOwner() = Unit
    fun failHttp(handle: Long, id: Long, kind: Int, message: String, at: Long) {
        failures.add(kind)
        dispatched.complete(Unit)
    }

    override fun execute(method: String, url: String, headers: List<Pair<String, String>>,
        body: ByteArray, maxBytes: Int, priority: Int, onDone: (HttpReply) -> Unit): HttpCallHandle {
        sent.add(url to headers)
        if (reject) onDone(HttpReply(401, emptyList(), byteArrayOf()))
        dispatched.complete(Unit)
        return object : HttpCallHandle { override fun cancel() = Unit }
    }
}

suspend fun main() {
    val provider = ExactModuleContext()
    fun window() = Account(provider, "issuer", "", "token", "profile", "", "", "", name, "$api/books") { _, result ->
        result.code.toByteArray()
    }
    var account = window()
    fun request(case: String, allowed: Boolean, url: String = "$api/me",
        rewrite: String = "", value: String = "\u0000$name") {
        val host = ExactActivity(account, rewrite)
        val extra = "Accept" to "application/json"
        val headers = listOf(extra, "Authorization" to value)
        host.dispatchHttp(DecodedHttpRequest(1, "GET", url, headers, byteArrayOf(), 0))
        host.dispatched.get(10, TimeUnit.SECONDS)
        if (allowed) {
            val expected = listOf(extra, "Authorization" to "Bearer demo")
            check(host.sent == listOf(url to expected) && host.failures.isEmpty()) { case }
        } else {
            check(host.sent.isEmpty() && host.failures == listOf(HTTP_FAIL_REFUSED)) { case }
        }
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
    provider.refresh = "first"
    check(signIn() == "signed_in")
    provider.now += 2000
    provider.refresh = "second"
    request("renew expired bearer", true)
    check(provider.grants == listOf("first"))
    account = window()
    account.reply(provider, "exactAccount")
    request("restore rotated grant", true)
    check(provider.grants == listOf("first", "second"))
    val headers = listOf("Authorization" to "\u0000$name")
    for ((method, attempts) in listOf("GET" to 2, "POST" to 1)) {
        val host = ExactActivity(account, "")
        host.reject = true
        host.dispatchHttp(DecodedHttpRequest(1, method, "$api/me", headers, byteArrayOf(), 0))
        check(host.status.get(10, TimeUnit.SECONDS) == 401)
        check(host.sent.size == attempts) { "retry $method" }
    }
    check(provider.grants.size == 3)
    provider.now += 2000
    val entered = CompletableFuture<Unit>()
    val release = CompletableFuture<Unit>()
    provider.beforeRefresh = {
        entered.complete(Unit)
        release.get(10, TimeUnit.SECONDS)
    }
    fun pending() = ExactActivity(account, "").also {
        it.dispatchHttp(DecodedHttpRequest(1, "GET", "$api/me", headers, byteArrayOf(), 0))
    }
    val group = List(3) { pending() }
    entered.get(10, TimeUnit.SECONDS)
    release.complete(Unit)
    for (host in group) {
        host.dispatched.get(10, TimeUnit.SECONDS)
        check(host.sent.size == 1)
    }
    check(provider.grants.size == 4)
    provider.now += 2000
    val finish = CompletableFuture<Unit>()
    provider.beforeRefresh = { finish.get(10, TimeUnit.SECONDS) }
    val late = pending()
    check(account.reply(provider, "exactSignOut").decodeToString() == "signed_out")
    finish.complete(Unit)
    late.dispatched.get(10, TimeUnit.SECONDS)
    check(late.sent.isEmpty())
    account = window()
    account.reply(provider, "exactAccount")
    request("forget grant", false)
    provider.seconds = Long.MAX_VALUE
    check(signIn() == "signed_in") { "long lifetime" }
    request("long lifetime", true)
}

interface ExactOperationEntry {
    interface Bearer {
        fun value(): String?
        fun refresh(done: (signedOut: Boolean) -> Unit)
    }
}
