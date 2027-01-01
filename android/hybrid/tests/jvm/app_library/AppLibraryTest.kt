package exact.android

import java.io.File
import java.lang.reflect.InvocationTargetException
import java.net.URLClassLoader
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit

// The frame scheduler compiles with the loader but never runs on the desktop JVM.
internal interface ExactActivity {
    val activityResumed: Boolean
}

internal typealias PressOwner = java.util.concurrent.Executor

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

    val install = AppCodeNative::class.java.getDeclaredMethod(
        "install",
        Long::class.javaPrimitiveType,
        String::class.java,
        ClassLoader::class.java,
        AuthFenceWaker::class.java,
        Long::class.javaPrimitiveType,
    )
    val refused = runCatching { install.invoke(null, session, probeLib, null, waker, 0L) }
    val why = (refused.exceptionOrNull() as? InvocationTargetException)?.cause?.message
    check(why?.contains("ClassLoader") == true) { "A null ClassLoader gave $why" }

    Native.destroy(session)
    Native.appDestroy(app)

    val context = android.content.Context(File(appOnlyDir.parentFile, "device"))
    check(editedAppCode(context) == null) { "The app takes the library in its APK until an edit" }
    val folder = File(context.codeCacheDir, "exact-app-code").apply { mkdirs() }
    File(folder, "current").writeText("7-2.so\n")
    check(editedAppCode(context) == null) { "A library that Android cleared is not the last edit" }
    File(folder, "7-2.so").writeText("")
    check(editedAppCode(context) == File(folder, "7-2.so").path) { "It takes the library that current names" }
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
