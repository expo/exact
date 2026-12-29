// Command-line entry point for Android `app_process` (and host JVM self-test) that loads
// `libexact_kotlin_shim` and runs the Notes fixture timings (LLP 1279, step 1, item 9).
package exact.notes.bench

import java.io.File

object BenchNative {
    @JvmStatic
    external fun runBench(shimPath: String, smoke: Boolean): Int
}

fun main(args: Array<String>) {
    var dir = "."
    var smoke = false
    for (arg in args) {
        if (arg == "--smoke") smoke = true else dir = arg
    }
    val base = File(dir).canonicalFile
    val ext = if (System.getProperty("os.name", "").lowercase().contains("mac")) "dylib" else "so"
    val shim = File(base, "libexact_kotlin_shim.$ext")
    val bench = File(base, "libexact_kotlin_bench.$ext")
    require(shim.isFile) { "missing shim library: ${shim.path}" }
    require(bench.isFile) { "missing bench library: ${bench.path}" }
    System.load(shim.path)
    System.load(bench.path)
    val rc = BenchNative.runBench(shim.path, smoke)
    if (rc != 0) {
        throw RuntimeException("bench failed with code $rc")
    }
}
