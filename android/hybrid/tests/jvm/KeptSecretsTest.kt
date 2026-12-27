package exact.android

import android.security.keystore.DeviceKeys
import java.io.File
import java.lang.reflect.InvocationTargetException
import java.nio.file.Files
import java.security.Security

/**
 * Seals and opens kept secrets with the AES-GCM cipher, under a stand-in for the device's
 * Keystore. `main` runs every case against [KeptSecretsCipher], then against each seeded copy
 * named in its arguments, which the runner compiled into a package of that name and which must
 * each fail a case.
 */
object KeptSecretsTest {
    private const val OVERHEAD = 12 + 16

    /** What one call of the cipher gave: bytes, null for a lost key, or a failure. */
    private sealed interface Answer {
        data class Bytes(val bytes: ByteArray) : Answer
        data object Lost : Answer
        data class Failed(val cause: Throwable) : Answer
    }

    /** Ciphers compiled into [pkg], each over the store folder [directory]. */
    private class Copy(private val pkg: String, private val directory: File) {
        fun cipher(): Any = Class.forName("$pkg.KeptSecretsCipher")
            .getDeclaredConstructor(File::class.java)
            .apply { isAccessible = true }
            .newInstance(directory)

        fun seal(cipher: Any, name: String, data: ByteArray) = call(cipher, true, name, data)
        fun open(cipher: Any, name: String, data: ByteArray) = call(cipher, false, name, data)

        private fun call(cipher: Any, seal: Boolean, name: String, data: ByteArray): Answer = try {
            val method = cipher.javaClass.methods.single { it.name == "seal" }
            when (val bytes = method.invoke(cipher, seal, name, data)) {
                null -> Answer.Lost
                else -> Answer.Bytes(bytes as ByteArray)
            }
        } catch (e: InvocationTargetException) {
            Answer.Failed(e.cause ?: e)
        }
    }

    private fun Answer.bytes() = (this as? Answer.Bytes)?.bytes
    private fun Answer.holds(value: ByteArray) = bytes()?.contentEquals(value) == true

    private fun failures(pkg: String): List<String> {
        val directory = Files.createTempDirectory("exact-secrets").toFile()
        try {
            return cases(Copy(pkg, directory), directory)
        } catch (e: ReflectiveOperationException) {
            return listOf("threw ${e.cause ?: e}")
        } finally {
            directory.deleteRecursively()
        }
    }

    private fun cases(copy: Copy, directory: File): List<String> {
        DeviceKeys.made.clear()
        val failed = mutableListOf<String>()
        fun check(case: String, holds: Boolean) {
            if (!holds) failed += case
        }
        val value = "otpauth-key".toByteArray()
        val cipher = copy.cipher()
        val sealed = copy.seal(cipher, "totp.entries", value).bytes() ?: return listOf("seal")
        check("size", sealed.size == value.size + OVERHEAD)
        check("hidden", !String(sealed, Charsets.ISO_8859_1).contains("otpauth-key"))
        check("roundtrip", copy.open(cipher, "totp.entries", sealed).holds(value))
        val again = copy.seal(cipher, "totp.entries", value).bytes()
        check("fresh-iv", again != null && !again.contentEquals(sealed))
        check("bound-name", copy.open(cipher, "totp.backup", sealed) is Answer.Failed)
        val accented = copy.seal(cipher, "clés", value).bytes()
        check("utf8-name", accented != null && copy.open(cipher, "clés", accented).holds(value))
        for (index in listOf(0, 11, 12, sealed.size - 1)) {
            val tampered = sealed.copyOf().also { it[index] = (it[index].toInt() xor 1).toByte() }
            check("tamper-$index", copy.open(cipher, "totp.entries", tampered) is Answer.Failed)
        }
        val short = sealed.copyOf(OVERHEAD - 1)
        check("short", copy.open(cipher, "totp.entries", short) is Answer.Failed)
        val empty = copy.seal(cipher, "empty", ByteArray(0)).bytes()
        val opened = empty?.let { copy.open(cipher, "empty", it).bytes() }
        check("empty", empty?.size == OVERHEAD && opened?.size == 0)
        val large = ByteArray(64 * 1024) { it.toByte() }
        val sealedLarge = copy.seal(cipher, "large", large).bytes()
        check("large", sealedLarge != null && copy.open(cipher, "large", sealedLarge).holds(large))
        check("relaunch", copy.open(copy.cipher(), "totp.entries", sealed).holds(value))
        check("one-key", DeviceKeys.made.keys == setOf("exact.secrets"))

        // A restore to another device, or cleared app data, leaves files without their key.
        val names = listOf("k-totp.entries", "k-other").map { File(directory, it) }
        names.forEach { it.writeBytes(sealed) }
        val lease = File(directory, ".lease").apply { writeText("") }
        DeviceKeys.made.clear()
        val relaunched = copy.cipher()
        check("lost-reads-absent", copy.open(relaunched, "totp.entries", sealed) == Answer.Lost)
        check("lost-keeps-files", names.all(File::exists) && DeviceKeys.made.isEmpty())
        val resealed = copy.seal(relaunched, "totp.entries", value).bytes()
        check("lost-new-key", resealed != null && DeviceKeys.made.keys == setOf("exact.secrets"))
        check("lost-retires-names", names.none(File::exists))
        check("lost-keeps-lease", lease.exists())
        check("lost-old-refused", copy.open(relaunched, "totp.entries", sealed) is Answer.Failed)
        val reopened = resealed?.let { copy.open(relaunched, "totp.entries", it) }
        check("lost-new-opens", reopened?.holds(value) == true)

        Security.removeProvider(DeviceKeys.name)
        try {
            check("no-keystore", copy.seal(copy.cipher(), "totp.entries", value) is Answer.Failed)
        } finally {
            Security.addProvider(DeviceKeys)
        }
        return failed
    }

    @JvmStatic
    fun main(args: Array<String>) {
        Security.addProvider(DeviceKeys)
        val failed = failures("exact.android")
        check(failed.isEmpty()) { "KeptSecretsCipher failed: $failed" }
        for (seed in args) {
            check(failures("exact.android.$seed").isNotEmpty()) { "seed $seed passed every case" }
        }
        println("KeptSecretsTest passed; refused ${args.size} seeds")
    }
}
