package exact.android

import android.content.Context
import android.content.ContextWrapper
import android.net.http.UploadDataSink
import android.os.Looper
import java.io.BufferedInputStream
import java.io.IOException
import java.io.ByteArrayOutputStream
import java.net.ConnectException
import java.net.HttpURLConnection
import java.net.URL
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.NoRouteToHostException
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import java.nio.ByteBuffer
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

private val loopback = InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1))

internal fun testConnection(url: URL): HttpURLConnection = if (url.path == "/after-body") {
    object : HttpURLConnection(url) {
        private val output = ByteArrayOutputStream()
        override fun connect() = Unit
        override fun disconnect() = Unit
        override fun usingProxy() = false
        override fun getOutputStream() = output
        override fun getResponseCode(): Int {
            check(output.toString() == "a ticket") { "fallback after body: no complete body" }
            throw ConnectException("after body")
        }
    }
} else url.openConnection() as HttpURLConnection

private fun checkKind(label: String, expected: Int, actual: Int) {
    check(expected == actual) { "$label: expected $expected, got $actual" }
}

private fun codeTable() {
    // The API's complete code table, including a value from a future version.
    val kinds = listOf(4, 4, 0, 2, 0, 2, 4, 0, 4, 0, 0)
    for ((index, kind) in kinds.withIndex()) {
        checkKind("network code ${index + 1}", kind, classifyNetworkExceptionErrorCode(index + 1, true).first)
        val afterAttempt = if (kind == 4) 0 else kind
        checkKind("earlier attempt code ${index + 1}", afterAttempt,
            classifyNetworkExceptionErrorCode(index + 1, false).first)
    }
    checkKind("unknown network code", 0, classifyNetworkExceptionErrorCode(999, true).first)
    val errors = listOf(
        ConnectException() to 4,
        UnknownHostException() to 4,
        NoRouteToHostException() to 4,
        SocketException("reset") to 0,
        IOException("connection refused") to 0,
        javax.net.ssl.SSLException("connection lost") to 0,
        SocketTimeoutException() to 2,
        java.util.concurrent.TimeoutException() to 2,
        javax.net.ssl.SSLException("TLS read", SocketTimeoutException()) to 2,
    )
    for ((error, kind) in errors) {
        checkKind("fallback ${error.javaClass.simpleName}", kind, classifyUrlConnectionFailure(error, true).first)
        checkKind("fallback after sending ${error.javaClass.simpleName}", if (kind == 4) 0 else kind,
            classifyUrlConnectionFailure(error, false).first)
    }
    check(boundedHttpFailureCategory(4, null) == "network")
}

private fun send(backend: HttpBackend, url: String): HttpReply {
    val answer = CompletableFuture<HttpReply>()
    backend.executeWithin(0, "POST", url, emptyList(), "a ticket".toByteArray(), true, 1024,
        HTTP_PRIORITY_HIGH, { false }) { answer.complete(it) }
    return answer.get(20, TimeUnit.SECONDS)
}

private fun readRequest(input: BufferedInputStream) {
    val head = StringBuilder()
    while (!head.endsWith("\r\n\r\n")) {
        val byte = input.read()
        check(byte >= 0) { "the request ended in its headers" }
        head.append(byte.toChar())
    }
    val length = Regex("content-length: *(\\d+)", RegexOption.IGNORE_CASE)
        .find(head)?.groupValues?.get(1)?.toInt() ?: error("the request has no length")
    check(input.readNBytes(length).size == length) { "the request body ended early" }
}

/** Answers every attempt until the server closes: a client may repeat a handshake that failed. */
private fun refuseHandshakes(server: ServerSocket) {
    var attempts = 0
    while (true) {
        val socket = try { server.accept() } catch (error: SocketException) { break }
        attempts++
        socket.use {
            it.soTimeout = 20_000
            check(it.getInputStream().read() >= 0)
            it.getOutputStream().write("HTTP/1.1 400 Bad Request\r\n\r\n".toByteArray())
        }
    }
    check(attempts > 0) { "tls: no connection arrived" }
}

private fun serverCase(backend: HttpBackend, mode: String, closedPort: Int, contract: Boolean) {
    ServerSocket(0, 1, loopback).use { server ->
        server.soTimeout = 20_000
        val served = CompletableFuture<Unit>()
        thread(isDaemon = true) {
            try {
                if (mode == "tls") refuseHandshakes(server) else server.accept().use { socket ->
                    socket.soTimeout = 20_000
                    readRequest(BufferedInputStream(socket.getInputStream()))
                    // A second attempt cannot hide behind the first connection's failure.
                    server.close()
                    when (mode) {
                        "reset" -> socket.setSoLinger(true, 0)
                        "redirect" -> socket.getOutputStream().write(
                            ("HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:$closedPort/order\r\n" +
                                "Content-Length: 0\r\nConnection: close\r\n\r\n").toByteArray(),
                        )
                    }
                }
                served.complete(Unit)
            } catch (error: Throwable) {
                served.completeExceptionally(error)
            }
        }
        val scheme = if (mode == "tls") "https" else "http"
        val reply = send(backend, "$scheme://127.0.0.1:${server.localPort}/order")
        server.close()
        served.get(20, TimeUnit.SECONDS)
        val expected = if (mode == "redirect") 1 else 0
        checkKind(mode, expected, reply.failureKind)
        check(reply.status == 0) { "$mode: unexpected status ${reply.status}" }
    }
}

private fun lostReply(backend: HttpBackend) {
    try {
        ServerSocket(0, 1, loopback).use { server ->
            val url = "http://127.0.0.1:${server.localPort}/order"
            val served = CompletableFuture<Unit>()
            thread(isDaemon = true) {
                try {
                    server.accept().use { socket ->
                        socket.soTimeout = 20_000
                        val input = BufferedInputStream(socket.getInputStream())
                        readRequest(input)
                        socket.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".toByteArray())
                        readRequest(input)
                        server.close()
                    }
                    served.complete(Unit)
                } catch (error: Throwable) {
                    served.completeExceptionally(error)
                }
            }
            check(send(backend, url).status == 200) { "kept lost reply: warm request fails" }
            val reply = send(backend, url)
            served.get(20, TimeUnit.SECONDS)
            checkKind("kept lost reply", HTTP_FAIL_NETWORK, reply.failureKind)
            check(reply.status == 0) { "kept lost reply: unexpected status ${reply.status}" }
        }
    } finally {
        backend.shutdown()
    }
}

private fun proofs(backend: HttpBackend, contract: Boolean = true, resolvesName: Boolean = true) {
    try {
        Socket().use { reserved ->
            reserved.bind(InetSocketAddress(loopback, 0))
            val port = reserved.localPort
            val unsent = if (contract) 4 else 0
            checkKind("closed port", unsent, send(backend, "http://127.0.0.1:$port/order").failureKind)
            if (resolvesName) checkKind("unresolved name", unsent, send(backend, "http://nothing.invalid/order").failureKind)
            val modes = listOf("reset", "close", "tls") + if (contract) listOf("redirect") else emptyList()
            for (mode in modes) serverCase(backend, mode, port, contract)
        }
    } finally {
        backend.shutdown()
    }
}

private fun bodyRequest() {
    val sink = object : UploadDataSink() {
        override fun onReadSucceeded(finalChunk: Boolean) = Unit
        override fun onReadError(exception: Exception) = Unit
        override fun onRewindSucceeded() = Unit
        override fun onRewindError(exception: Exception) = Unit
    }
    val provider = RequestUploadProvider("a ticket".toByteArray(), true)
    check(!provider.asked) { "body request: asked before a read" }
    provider.read(sink, ByteBuffer.allocateDirect(64))
    check(provider.asked) { "body request: a read is not recorded" }
}

fun main(args: Array<String>) {
    // Android ends the process on an uncaught exception and prints it only to the device's log.
    try {
        prove(args.singleOrNull() == "device")
    } catch (error: Throwable) {
        error.printStackTrace(System.out)
        System.exit(1)
    }
    println("failure proofs passed")
    System.exit(0)
}

private fun prove(device: Boolean) {
    codeTable()
    uploadProofs()
    bodyRequest()
    check(writeFailedOnce(1, HttpReply(0, emptyList(), null)) &&
        !writeFailedOnce(1, HttpReply(0, emptyList(), null, HTTP_FAIL_UNSENT))) { "write failure kind" }
    val fallback = PooledUrlConnectionBackend()
    try {
        checkKind("fallback after body", HTTP_FAIL_NETWORK,
            send(fallback, "http://127.0.0.1/after-body").failureKind)
    } finally {
        fallback.shutdown()
    }
    emptyUploads(null)
    if (device) {
        @Suppress("DEPRECATION")
        Looper.prepareMainLooper()
        val activityThread = Class.forName("android.app.ActivityThread")
        val main = activityThread.getMethod("systemMain").invoke(null)
        val system = activityThread.getMethod("getSystemContext").invoke(main) as Context
        val context = object : ContextWrapper(system) {
            override fun getApplicationContext(): Context = this
        }
        emptyUploads(context)
        lostReply(PlatformHttpEngineBackend(context))
        lostReply(PooledUrlConnectionBackend())
        lostReply(LibraryFailureBackend(context))
        lostReply(LibraryFailureBackend())
        proofs(PlatformHttpEngineBackend(context))
        proofs(LibraryFailureBackend(context), contract = false)
    }
    proofs(PooledUrlConnectionBackend())
    proofs(AppFailureBackend(), contract = false, resolvesName = false)
    proofs(LibraryFailureBackend(), contract = false)
    otherClients(device)
}
