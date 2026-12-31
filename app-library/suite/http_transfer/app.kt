import exact.app.*

class TransferApp {
    suspend fun transferOp(op: String): String = when (op) {
        "start" -> {
            Http.transferEvents().use { events ->
                val info = Http.backgroundDownload(
                    "https://api.example.test/archive.bin",
                    "archive.bin",
                )
                    .id("bg-1")
                    .start()
                if (info.state == Http.TransferState.COMPLETED) {
                    return "${info.id}:${info.status ?: 200}:${info.bytesDone}"
                }
                while (true) {
                    val ev = events.next() ?: break
                    when (ev) {
                        is Http.TransferEvent.Completed -> if (ev.id == "bg-1") {
                            return "${ev.id}:${ev.status}:${ev.bytesDone}"
                        }
                        is Http.TransferEvent.Failed -> if (ev.id == "bg-1") {
                            throw ExactError.code("E_TRANSFER", ev.message)
                        }
                        else -> {}
                    }
                }
                throw ExactError.code("E_TRANSFER", "transfer stream ended")
            }
        }
        "find" -> {
            val found = Http.backgroundTransfer("bg-1")
                ?: throw ExactError.code("E_MISSING", "bg-1 missing after reload")
            val list = Http.backgroundTransfers()
            if (list.none { it.id == "bg-1" }) {
                throw ExactError.code("E_MISSING", "bg-1 missing from list")
            }
            val body = Files.Private.readString("archive.bin") ?: ""
            "found:${found.state.wireName}:$body"
        }
        "cancel" -> {
            Http.backgroundDownload("https://api.example.test/slow.bin", "slow.bin")
                .id("bg-2")
                .start()
            val ok = Http.cancelBackgroundTransfer("bg-2")
            if (!ok) throw ExactError.code("E_CANCEL", "cancel returned false")
            val found = Http.backgroundTransfer("bg-2")
            if (found?.state != Http.TransferState.CANCELLED) {
                throw ExactError.code("E_CANCEL", "transfer not marked cancelled")
            }
            "cancelled"
        }
        else -> throw ExactError.code("E_BAD_OP", op)
    }
}

val exactApp = exactExport(::TransferApp, "transferOp")
