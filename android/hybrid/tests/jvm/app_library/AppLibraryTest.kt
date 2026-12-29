package exact.android

import java.io.File
import java.net.URLClassLoader
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit

fun main(args: Array<String>) {
    val hostLib = args[0]
    val probeLib = args[1]
    val planFile = File(args[2])
    val appOnlyDir = File(args[3])

    System.load(hostLib)

    // Verify AppOnlySecret is NOT on the system classpath (so plain FindClass on a native thread fails).
    check(runCatching { Class.forName("exact.testonly.AppOnlySecret") }.isFailure) {
        "AppOnlySecret must not be visible on the system classpath"
    }

    val appLoader = URLClassLoader(arrayOf(appOnlyDir.toURI().toURL()), Measurer::class.java.classLoader)
    val plan = planFile.readBytes()
    val app = Native.appCreate(plan)
    check(app != 0L)

    val wake = Semaphore(0)
    val waker = object : AuthFenceWaker {
        override fun onAuthFenceWake() = wake.release()
    }
    val session = Native.createInApp(
        app, 1L, true, false, "/", null, null,
        390f, 844f, 16f, 0f, 0f, 0f, 0f, false, Measurer, waker,
    )
    check(session != 0L)

    val installed = AppCodeNative.install(session, probeLib, appLoader, waker, 0L)
    check(installed) { "AppCodeNative.install returned false" }

    val expected = "found-via-app-classloader".toByteArray(Charsets.UTF_8)
    var found = false
    val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(10)
    while (!found && System.nanoTime() < deadline) {
        val delta = Native.takeDelta(session)
        if (delta != null) {
            val frame = ByteBuffer.wrap(delta).order(ByteOrder.LITTLE_ENDIAN)
            val rev = frame.long
            val gen = frame.int
            check(Native.acknowledgeDelta(session, Native.inFlightSeq(session), rev, gen))
            if (containsSubarray(delta, expected)) {
                found = true
                break
            }
            continue
        }
        val remainingMs = TimeUnit.NANOSECONDS.toMillis(deadline - System.nanoTime()).coerceAtLeast(1)
        check(wake.tryAcquire(remainingMs, TimeUnit.MILLISECONDS)) {
            "timed out waiting for probe library wake"
        }
        AppCodeNative.wake(session, 1L)
    }
    check(found) { "probe library never returned classloader result" }

    // Null classLoader must be refused cleanly (fail closed).
    @Suppress("UNCHECKED_CAST")
    val nullRefused = runCatching {
        val method = AppCodeNative::class.java.getDeclaredMethod(
            "install",
            Long::class.javaPrimitiveType,
            String::class.java,
            ClassLoader::class.java,
            AuthFenceWaker::class.java,
            Long::class.javaPrimitiveType,
        )
        method.invoke(null, session, probeLib, null, waker, 0L)
    }
    check(nullRefused.isFailure) { "null ClassLoader must fail closed" }

    Native.destroy(session)
    Native.appDestroy(app)

    // Verify AppCodeDev stages under a new filename marked read-only BEFORE dlopen (Android 17 DCL).
    val staging = File(appOnlyDir.parentFile, "dcl-stage").apply { mkdirs() }
    val ctx = android.content.Context(staging)
    val extAppCode = File(ctx.getExternalFilesDir(null)!!, "exact-app-code").apply { mkdirs() }
    File(extAppCode, "edit_1.so").writeBytes(byteArrayOf(1, 2, 3, 4))
    File(extAppCode, "current").writeText("edit_1.so\n")
    val firstPath = stageDevLibrary(ctx)!!
    val firstFile = File(firstPath)
    check(firstFile.name == "edit_1.so" && firstFile.isFile && !firstFile.canWrite()) {
        "staged dev library must exist with new name and be read-only: $firstPath"
    }

    File(extAppCode, "edit_2.so").writeBytes(byteArrayOf(5, 6, 7, 8))
    File(extAppCode, "current").writeText("edit_2.so\n")
    val secondPath = stageDevLibrary(ctx)!!
    val secondFile = File(secondPath)
    check(secondFile.name == "edit_2.so" && secondFile.isFile && !secondFile.canWrite()) {
        "second staged dev library must use new name and be read-only: $secondPath"
    }
    check(!firstFile.exists()) { "prior staged dev library should be cleaned up" }
}

private fun containsSubarray(haystack: ByteArray, needle: ByteArray): Boolean {
    outer@ for (i in 0..(haystack.size - needle.size)) {
        for (j in needle.indices) {
            if (haystack[i + j] != needle[j]) continue@outer
        }
        return true
    }
    return false
}
