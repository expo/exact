// Answers the sources of `app-library/fixtures/net_rules.rs`, which state what a kit does when a
// task waits on the host, stops waiting, or ends.
package exact.notes

import exact.app.ExactError
import exact.app.Http
import exact.app.PackageEvents
import exact.app.Packages
import exact.app.Socket
import exact.app.Value
import exact.app.fork
import exact.app.sleepMs
import exact.app.withTimeoutMs

/** Reads for a moment. The host ends it, and most often nothing has arrived by then. */
private suspend fun <T> readBriefly(read: suspend () -> T?): T? = try {
    withTimeoutMs(1L, read)
} catch (_: Exception) {
    null
}

private fun text(message: Socket.Message?): String = (message as? Socket.Message.Text)?.text ?: "none"

private fun text(bytes: ByteArray?): String = bytes?.decodeToString() ?: "none"

private suspend fun subscribe(): PackageEvents<String> =
    Packages.subscribe("@test/bytes", "news", Value.List(emptyList())) { value, _ -> value.text }

private suspend fun sendCode(sender: Http.BodySender): String = try {
    sender.send("nobody reads this")
    "sent"
} catch (e: ExactError) {
    e.code
}

internal class Rules {
    private var kept: Socket? = null

    suspend fun call(source: String): Value = Value.Text(answer(source))

    private suspend fun answer(source: String): String = when (source) {
        "rules open and keep" -> {
            kept = Socket.connect("wss://chat.test/live").open()
            sleepMs(3_600_000L)
            ""
        }

        "rules read kept" -> text(kept?.recv())

        "rules two socket readers" -> {
            val socket = Socket.connect("wss://chat.test/live").open()
            val first = fork { text(socket.recv()) }
            val second = fork { text(socket.recv()) }
            listOf(first.await(), second.await()).sorted().joinToString(" ")
        }

        "rules two reply readers" -> Http.get("https://api.test/").open().use { reply ->
            val first = fork { text(reply.chunk()) }
            val second = fork { text(reply.chunk()) }
            sleepMs(1L)
            listOf(first.await(), second.await()).sorted().joinToString(" ")
        }

        "rules stopped read" -> Http.get("https://api.test/").open().use { reply ->
            readBriefly { reply.chunk() }
            sleepMs(1L)
            text(reply.chunk())
        }

        "rules read in time" -> Http.get("https://api.test/").open().use { reply ->
            text(readBriefly { reply.chunk() } ?: reply.chunk())
        }

        "rules refused upload" -> {
            val (sender, body) = Http.bodyChannel()
            val waiting = fork { sendCode(sender) }
            val reply = Http.post("https://api.test/").bodyStream(body).open()
            while (reply.chunk() != null) continue
            "${reply.status} ${waiting.await()} ${sendCode(sender)}"
        }

        "rules closed upload" -> {
            val (sender, body) = Http.bodyChannel()
            val waiting = fork { sendCode(sender) }
            val reply = Http.post("https://api.test/").bodyStream(body).open()
            sender.close()
            "${reply.status} ${waiting.await()}"
        }

        "rules package bytes" -> {
            val views = ArrayList<ByteArray>()
            val args = Value.List(listOf(Packages.encodeBytes("to".encodeToByteArray(), views)))
            val reply = Packages.call("@test/bytes", "send", args, views)
            text(Packages.decodeBytes(reply.value, reply.views))
        }

        "rules package events" -> subscribe().use { events ->
            readBriefly { events.next() }
            Packages.call("@test/bytes", "go", Value.List(emptyList()))
            val heard = ArrayList<String>()
            try {
                while (true) heard.add(events.next() ?: break)
            } catch (e: ExactError) {
                heard.add(e.code)
            }
            heard.joinToString(" ")
        }

        "rules stopped event" -> subscribe().use { events ->
            readBriefly { events.next() }
            sleepMs(1L)
            events.next() ?: "none"
        }

        "rules http error" -> try {
            Http.get("https://api.test/").open().close()
            "opened"
        } catch (e: Http.Error) {
            "${e.code} ${e.kind.name.lowercase()}"
        }

        "rules socket error" -> try {
            Socket.connect("wss://chat.test/live").open()
            "opened"
        } catch (e: Socket.Error) {
            "${e.code} ${e.kind.name.lowercase().replace('_', ' ')} ${e.status}"
        }

        "rules transfer error" -> try {
            Http.backgroundTransfers()
            "listed"
        } catch (e: Http.Error) {
            "${e.code} ${e.kind.name.lowercase().replace('_', ' ')}"
        }

        else -> throw ExactError.code("E_ARGUMENTS", source)
    }
}
