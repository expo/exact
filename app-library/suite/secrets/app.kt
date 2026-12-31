import exact.app.*

class SecretsApp {
    suspend fun secretOp(op: String): String = when (op) {
        "read" -> Secrets.readString("token") ?: "missing"
        "big" -> {
            val payload = ByteArray(72 * 1024) { 'K'.code.toByte() }
            Secrets.write("token", payload)
            val got = Secrets.read("token") ?: ByteArray(0)
            "big:${got.size}"
        }
        "denied" -> try {
            Secrets.read("ungranted")
            throw ExactError.code("E_BUG", "ungranted key succeeded")
        } catch (err: ExactError) {
            if (err.code == "E_DENIED") "denied" else throw err
        }
        "save" -> {
            Secrets.write("token", "after-reload")
            "saved"
        }
        "delete" -> {
            Secrets.delete("token")
            "deleted"
        }
        "keys" -> {
            val k1 = Secrets.Keys.make("hw_key")
            val k2 = Secrets.Keys.make("hw_peer")
            val sig = Secrets.Keys.sign("hw_key", "challenge".encodeToByteArray())
            val s1 = Secrets.Keys.agree("hw_key", k2.publicKey)
            val s2 = Secrets.Keys.agree("hw_peer", k1.publicKey)
            Secrets.Keys.delete("hw_key")
            val gone = Secrets.Keys.publicKey("hw_key") == null
            if (k1.publicKey.size == 65 && sig.isNotEmpty() && s1.contentEquals(s2) && s1.size == 32 && gone) {
                "keys-ok"
            } else {
                "keys-bad"
            }
        }
        else -> throw ExactError.code("E_BAD_OP", op)
    }
}

val exactApp = exactExport(::SecretsApp, "secretOp")
