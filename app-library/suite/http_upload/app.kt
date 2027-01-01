import exact.app.*

class UploadApp {
    suspend fun uploadOp(op: String): String = when (op) {
        "stream" -> {
            val (tx, body) = Http.bodyChannel()
            spawn {
                try {
                    tx.send("{\"part\":\"A-")
                    tx.send("B\"}")
                } finally {
                    tx.close()
                }
            }
            val reply = Http.post("https://api.example.test/stream-up")
                .bodyStream(body)
                .send()
            "${reply.status}:${reply.text()}"
        }
        "file" -> {
            Files.Private.write("up.txt", "{\"v\":123456}")
            val reply = Http.put("https://api.example.test/file-up")
                .bodyFile("up.txt")
                .send()
            "${reply.status}:${reply.text()}"
        }
        "range" -> {
            val reply = Http.put("https://api.example.test/range-up")
                .bodyFileRange("up.txt", 5L, 6L)
                .send()
            "${reply.status}:${reply.text()}"
        }
        "download" -> {
            val saved = Http.get("https://api.example.test/download")
                .saveToFile("saved.txt")
            val content = Files.Private.readString("saved.txt") ?: ""
            "${saved.bytesWritten}:$content"
        }
        else -> throw ExactError.code("E_BAD_OP", op)
    }
}

val exactApp = exactExport(::UploadApp, "uploadOp")
