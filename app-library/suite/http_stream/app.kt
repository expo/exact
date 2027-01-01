import exact.app.*

class StreamApp {
    private var kept: Http.StreamReply? = null

    suspend fun streamOp(op: String): String = when (op) {
        "open" -> {
            val reply = Http.get("https://api.example.test/stream").open()
            val mode = reply.header("x-mode") ?: ""
            val first = (reply.chunk() ?: ByteArray(0)).decodeToString()
            val status = reply.status
            kept = reply
            "$status:$mode:$first"
        }
        "next" -> {
            val reply = kept ?: throw ExactError.code("E_STATE", "no open stream")
            (reply.chunk() ?: ByteArray(0)).decodeToString()
        }
        "rest" -> {
            val reply = kept ?: throw ExactError.code("E_STATE", "no open stream")
            kept = null
            val out = StringBuilder()
            reply.use { r ->
                while (true) {
                    val part = r.chunk() ?: break
                    out.append(part.decodeToString())
                }
            }
            "$out:eof"
        }
        "whole" -> {
            val reply = Http.get("https://api.example.test/stream").send()
            "${reply.status}:${reply.text()}"
        }
        else -> throw ExactError.code("E_BAD_OP", op)
    }
}

val exactApp = exactExport(::StreamApp, "streamOp")
