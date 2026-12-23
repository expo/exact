package exact.local.supabase

import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.io.IOException
import java.nio.channels.FileChannel
import java.nio.file.Files
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal class Tokens(val user: String, val access: String, val refresh: String, val expires: Long) {
    init {
        require(user.isNotBlank() && refresh.isNotBlank())
        require(access.matches(Regex("[A-Za-z0-9._~-]+")))
    }
}

internal interface Service {
    fun authenticate(refresh: String?): Tokens
    fun insert(access: String, bodies: List<String>)
    fun revoke(access: String)
}

// The caller holds the project's file lock from the read through the last POST.
internal class BatchSession(
    private val root: File,
    private val key: (writing: Boolean) -> SecretKey,
    private val api: Service,
    private val now: () -> Long,
) {
    private val file = File(root, "session")
    private class Login(val id: String, val tokens: Tokens)

    fun open(createAfterSignOut: Boolean): String {
        if (!Files.notExists(file.toPath())) {
            read()?.let { return it.id }
            if (!createAfterSignOut) return ""
        }
        val login = Login(UUID.randomUUID().toString(), api.authenticate(null))
        save(login)
        return login.id
    }

    private fun current(id: String): Tokens {
        val login = checkNotNull(read())
        check(login.id == id)
        return login.tokens
    }

    fun push(id: String, bodies: List<String>) {
        require(bodies.size in 1..100 && bodies.all { it.length in 1..2048 })
        val previous = current(id)
        val tokens = if (previous.expires > now() + 60) previous else {
            val fresh = api.authenticate(previous.refresh)
            check(fresh.user == previous.user && fresh.expires > now() + 60)
            save(Login(id, fresh))
            fresh
        }
        api.insert(tokens.access, bodies)
    }

    fun signOut(id: String): Boolean {
        val tokens = current(id)
        // Keep a signed-out record even if revocation fails or the app is killed.
        save(null)
        return try {
            api.revoke(tokens.access)
            true
        } catch (_: IOException) {
            false
        }
    }

    private fun read(): Login? {
        val bytes = file.readBytes()
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key(false), GCMParameterSpec(128, bytes, 0, 12))
        val data = cipher.doFinal(bytes, 12, bytes.size - 12)
        if (data.isEmpty()) return null
        return DataInputStream(data.inputStream()).use {
            Login(it.readUTF(), Tokens(it.readUTF(), it.readUTF(), it.readUTF(), it.readLong()))
        }
    }

    private fun save(login: Login?) {
        val data = ByteArrayOutputStream()
        if (login != null) DataOutputStream(data).use {
            it.writeUTF(login.id)
            it.writeUTF(login.tokens.user)
            it.writeUTF(login.tokens.access)
            it.writeUTF(login.tokens.refresh)
            it.writeLong(login.tokens.expires)
        }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key(true))
        check(cipher.iv.size == 12)
        val temp = File(root, "pending")
        temp.outputStream().use {
            it.write(cipher.iv)
            it.write(cipher.doFinal(data.toByteArray()))
            it.fd.sync()
        }
        Files.move(temp.toPath(), file.toPath(), ATOMIC_MOVE)
        FileChannel.open(root.toPath()).use { it.force(true) }
    }
}
