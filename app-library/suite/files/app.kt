import exact.app.*

class FilesApp {
    suspend fun fileOp(op: String): String = when (op) {
        "write" -> {
            Files.Private.write("notes/hello.txt", "from-files")
            "wrote"
        }
        "read" -> Files.Private.readString("notes/hello.txt") ?: "missing"
        "list" -> Files.Private.list("notes").joinToString(",")
        "remove" -> {
            Files.Private.remove("notes/hello.txt")
            "removed"
        }
        else -> throw ExactError.code("E_BAD_OP", op)
    }
}

val exactApp = exactExport(::FilesApp, "fileOp")
