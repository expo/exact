import exact.app.*

class WsApp {
    private var kept: Socket? = null

    suspend fun wsOp(op: String): String = when (op) {
        "open" -> {
            val sock = Socket.connect("wss://chat.example.test/live")
                .protocol("chat.v1")
                .open()
            val proto = sock.protocol
            val first = (sock.recv() as? Socket.Message.Text)?.text
                ?: throw ExactError.code("E_MSG", "expected opening text message")
            kept = sock
            "$proto:$first"
        }
        "exchange" -> {
            val sock = kept ?: throw ExactError.code("E_STATE", "no open socket")
            sock.sendText("ping-from-app")
            val second = (sock.recv() as? Socket.Message.Text)?.text
                ?: throw ExactError.code("E_MSG", "expected reply text message")
            second
        }
        "close" -> {
            val sock = kept ?: throw ExactError.code("E_STATE", "no open socket")
            kept = null
            val info = sock.close(4001, "done")
            "closed:${info.code}:${info.reason}"
        }
        "denied" -> try {
            Socket.connect("wss://evil.example.test/nope").open()
            throw ExactError.code("E_UNEXPECTED", "denied socket succeeded")
        } catch (_: Throwable) {
            "denied"
        }
        else -> throw ExactError.code("E_BAD_OP", op)
    }
}

val exactApp = exactExport(::WsApp, "wsOp")
