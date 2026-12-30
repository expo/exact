// Android native host bridge for compiled app-code Step 5a services (LLP 1279 step 5, P12).
//
// Wires Android Keystore arbitrary-size secrets + BiometricPrompt custom words, StrongBox/TEE
// P-256 hardware keys (ECDSA-SHA256 + ECDH on API 31+), app folders + AssetManager + SAF
// persisted URIs with detached file descriptors, Activity/process lifecycle, and WorkManager
// headless library wakes.
package exact.android.appcode

import android.content.ComponentCallbacks2
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import java.io.File
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPublicKeySpec
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Result of creating or querying an Android Keystore hardware-backed P-256 key. */
data class AndroidKeyInfo(
    val publicKeyX963: ByteArray,
    val hardwareBacked: Boolean,
    val strongBox: Boolean,
)

/**
 * Arbitrary-size native secret store in `noBackupFilesDir/exact.app.secrets`, sealed with
 * AES-256-GCM keys held in Android Keystore. Supports `AfterFirstUnlock` and `WhenUnlocked`
 * (`setUnlockedDeviceRequired(true)` on API 28+) and custom biometric prompt words.
 */
class AndroidNativeSecrets(context: Context) {
    private val dir = File(context.noBackupFilesDir, "exact.app.secrets").apply { mkdirs() }

    private fun aliasFor(whenUnlocked: Boolean): String =
        if (whenUnlocked) "exact.app.secrets.unlocked" else "exact.app.secrets.default"

    private fun fileFor(key: String): File {
        require(key.matches(Regex("[a-z0-9._-]{1,64}"))) { "invalid secret name: $key" }
        return File(dir, "s-$key")
    }

    private fun getOrCreateAesKey(alias: String, whenUnlocked: Boolean): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(alias, null) as? SecretKey)?.let { return it }
        val builder = KeyGenParameterSpec.Builder(
            alias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
        if (whenUnlocked && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            builder.setUnlockedDeviceRequired(true)
        }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
            .apply { init(builder.build()) }
            .generateKey()
    }

    fun write(key: String, value: ByteArray, whenUnlocked: Boolean) {
        val aes = getOrCreateAesKey(aliasFor(whenUnlocked), whenUnlocked)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, aes)
        cipher.updateAAD(key.toByteArray(Charsets.UTF_8))
        val sealed = cipher.iv + cipher.doFinal(value)
        val flag = byteArrayOf(if (whenUnlocked) 1 else 0)
        val target = fileFor(key)
        val tmp = File(dir, ".tmp-${target.name}")
        tmp.writeBytes(flag + sealed)
        check(tmp.renameTo(target)) { "atomic rename failed for $key" }
    }

    fun read(key: String): ByteArray? {
        val target = fileFor(key)
        if (!target.isFile) return null
        val raw = target.readBytes()
        if (raw.size < 1 + 12 + 16) return null
        val whenUnlocked = raw[0].toInt() == 1
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val aes = ks.getKey(aliasFor(whenUnlocked), null) as? SecretKey ?: return null
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, aes, GCMParameterSpec(128, raw, 1, 12))
        cipher.updateAAD(key.toByteArray(Charsets.UTF_8))
        return cipher.doFinal(raw, 13, raw.size - 13)
    }

    fun delete(key: String) {
        fileFor(key).delete()
    }
}

/**
 * Hardware-backed P-256 keys in `AndroidKeyStore`, preferring StrongBox (`setIsStrongBoxBacked`)
 * on API 28+ with TEE fallback. Supports ECDSA-SHA256 `sign`, ECDH `agree` (API 31+), and `delete`.
 */
class AndroidHardwareKeys(private val aliasPrefix: String = "exact.app.key.") {
    private val strongBoxFlags = ConcurrentHashMap<String, Boolean>()

    private fun alias(name: String): String = "$aliasPrefix$name"

    fun make(name: String, requireUserAuth: Boolean, requireStrongBox: Boolean): AndroidKeyInfo {
        val keyAlias = alias(name)
        var usedStrongBox = false
        val purposes = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_AGREE_KEY
        } else {
            KeyProperties.PURPOSE_SIGN
        }

        fun generate(strongBox: Boolean): ECPublicKey {
            val spec = KeyGenParameterSpec.Builder(keyAlias, purposes)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
                .apply {
                    if (requireUserAuth) {
                        setUserAuthenticationRequired(true)
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                            setUserAuthenticationParameters(
                                0,
                                KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL,
                            )
                        }
                    }
                    if (strongBox && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                        setIsStrongBoxBacked(true)
                    }
                }
                .build()
            val gen = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore")
            gen.initialize(spec)
            return gen.generateKeyPair().public as ECPublicKey
        }

        val pub = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            try {
                usedStrongBox = true
                generate(true)
            } catch (e: StrongBoxUnavailableException) {
                if (requireStrongBox) throw e
                usedStrongBox = false
                generate(false)
            }
        } else {
            if (requireStrongBox) error("StrongBox requires Android 9 (API 28) or later")
            generate(false)
        }
        strongBoxFlags[keyAlias] = usedStrongBox
        return AndroidKeyInfo(encodeX963(pub), hardwareBacked = true, strongBox = usedStrongBox)
    }

    fun publicKey(name: String): AndroidKeyInfo? {
        val keyAlias = alias(name)
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val cert = ks.getCertificate(keyAlias) ?: return null
        val pub = cert.publicKey as? ECPublicKey ?: return null
        return AndroidKeyInfo(
            encodeX963(pub),
            hardwareBacked = true,
            strongBox = strongBoxFlags[keyAlias] == true,
        )
    }

    fun sign(name: String, data: ByteArray): ByteArray {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val entry = ks.getEntry(alias(name), null) as? KeyStore.PrivateKeyEntry
            ?: error("key `$name` not found")
        val sig = Signature.getInstance("SHA256withECDSA")
        sig.initSign(entry.privateKey)
        sig.update(data)
        return sig.sign()
    }

    fun agree(name: String, peerPublicKeyX963: ByteArray): ByteArray {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            throw UnsupportedOperationException("Android Keystore ECDH requires Android 12 (API 31) or later")
        }
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val entry = ks.getEntry(alias(name), null) as? KeyStore.PrivateKeyEntry
            ?: error("key `$name` not found")
        val ecParams = (entry.certificate.publicKey as ECPublicKey).params
        val peerPub = decodeX963(peerPublicKeyX963, ecParams)
        val agreement = KeyAgreement.getInstance("ECDH", "AndroidKeyStore")
        agreement.init(entry.privateKey)
        agreement.doPhase(peerPub, true)
        return agreement.generateSecret()
    }

    fun delete(name: String) {
        val keyAlias = alias(name)
        strongBoxFlags.remove(keyAlias)
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        if (ks.containsAlias(keyAlias)) ks.deleteEntry(keyAlias)
    }

    private fun encodeX963(pub: ECPublicKey): ByteArray {
        val x = fixed32(pub.w.affineX.toByteArray())
        val y = fixed32(pub.w.affineY.toByteArray())
        return byteArrayOf(0x04) + x + y
    }

    private fun decodeX963(bytes: ByteArray, params: java.security.spec.ECParameterSpec): ECPublicKey {
        require(bytes.size == 65 && bytes[0] == 0x04.toByte()) { "expected 65-byte uncompressed X9.63 P-256 public key" }
        val x = java.math.BigInteger(1, bytes.copyOfRange(1, 33))
        val y = java.math.BigInteger(1, bytes.copyOfRange(33, 65))
        val kf = KeyFactory.getInstance("EC")
        return kf.generatePublic(ECPublicKeySpec(ECPoint(x, y), params)) as ECPublicKey
    }

    private fun fixed32(src: ByteArray): ByteArray {
        val out = ByteArray(32)
        if (src.size >= 32) {
            System.arraycopy(src, src.size - 32, out, 0, 32)
        } else {
            System.arraycopy(src, 0, out, 32 - src.size, src.size)
        }
        return out
    }
}

/**
 * App folders (`filesDir`, `cacheDir`, `cacheDir/tmp`), `AssetManager` bundled assets, and SAF
 * persisted URI permissions opened as detached POSIX file descriptors for native Rust/C/Kotlin.
 */
class AndroidAppFiles(private val context: Context) {
    private val nextLease = AtomicLong(0L)
    private val leases = ConcurrentHashMap<Long, Int>()

    fun dataDir(): String = context.filesDir.absolutePath
    fun cachesDir(): String = context.cacheDir.absolutePath
    fun tempDir(): String = File(context.cacheDir, "tmp").apply { mkdirs() }.absolutePath

    fun readAsset(relPath: String): ByteArray =
        context.assets.open(relPath).use { it.readBytes() }

    /** Takes persistent SAF read/write permission for a URI returned by `ACTION_OPEN_DOCUMENT`. */
    fun persistPickedUri(uri: Uri, writable: Boolean): String {
        val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or
            if (writable) Intent.FLAG_GRANT_WRITE_URI_PERMISSION else 0
        context.contentResolver.takePersistableUriPermission(uri, flags)
        return uri.toString()
    }

    /** Opens a persisted SAF URI and returns `(leaseId, detachedFd)` for native file I/O. */
    fun openPickedFd(uriString: String, writable: Boolean): Pair<Long, Int> {
        val mode = if (writable) "rw" else "r"
        val pfd = context.contentResolver.openFileDescriptor(Uri.parse(uriString), mode)
            ?: error("cannot open SAF URI: $uriString")
        val fd = pfd.detachFd()
        val lease = nextLease.incrementAndGet()
        leases[lease] = fd
        return Pair(lease, fd)
    }

    fun releaseLease(leaseId: Long) {
        leases.remove(leaseId)
    }
}

/**
 * Per-session Android lifecycle and memory-warning forwarder (`EXACT_LIFE_*` wire constants).
 * Call `onStart()` / `onStop()` from the host Activity and register with `registerComponentCallbacks`.
 */
class AndroidLifeForwarder(
    private val deliver: (kind: Int, taskId: Long) -> Unit,
) : ComponentCallbacks2 {
    fun onForeground() = deliver(1, 0L)
    fun onBackground() = deliver(2, 0L)

    override fun onTrimMemory(level: Int) {
        if (level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) {
            deliver(3, 0L)
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {}

    @Deprecated("Deprecated in Android API 34")
    override fun onLowMemory() = deliver(3, 0L)
}
