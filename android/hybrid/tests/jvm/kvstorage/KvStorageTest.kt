package exact.local.kv_storage

import android.content.Context
import exact.android.ExactModuleContext
import java.nio.file.Files
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit

suspend fun main() {
    val root = Files.createTempDirectory("kv-storage").toFile()
    try {
        val app = Context(root)
        val first = ExactModuleContext()
        fun call(session: ExactModuleContext) = ExactModuleContext(androidContext = app, session = session)
        val other = call(ExactModuleContext())
        check(setItem(call(first), "theme:mode", "draft", false))
        check(setItem(call(first), "theme:mode", "dark", true))
        check(getItem(call(first), "theme:mode", false) == "draft")
        check(getItem(other, "theme:mode", false) == null)
        check(getItem(other, "theme:mode", true) == "dark")
        check(setItem(call(first), "theme:mode", "edited", false))
        // Another provider can hold the application monitor while waiting for this write.
        val locked = CompletableFuture<Unit>()
        val written = CompletableFuture<Unit>()
        val holder = CompletableFuture.runAsync {
            synchronized(app) {
                locked.complete(Unit)
                written.get(10, TimeUnit.SECONDS)
            }
        }
        locked.get(10, TimeUnit.SECONDS)
        try {
            check(setItem(call(first), "theme:mode", "light", true))
        } finally {
            written.complete(Unit)
        }
        holder.join()
        check(getItem(call(first), "theme:mode", false) == "edited")
        check(getItem(other, "theme:mode", true) == "light")
        for (persistent in listOf(false, true)) {
            val keys = listOf("aaG", "aaa", "a".repeat(191))
            for (key in keys) check(setItem(call(first), key, key, persistent))
            check(listKeys(call(first), "aa", persistent) == keys)
            for (key in listOf("", ".hidden", ":bad", "a/b", "a\n", "a".repeat(192))) {
                check(runCatching { setItem(call(first), key, "bad", persistent) }
                    .exceptionOrNull() is IllegalArgumentException)
            }
            check(removeItem(call(first), "aaa", persistent))
            check(!removeItem(call(first), "aaa", persistent))
            check(getItem(call(first), "aaa", persistent) == null)
        }
        first.close()
        val next = call(ExactModuleContext())
        check(getItem(next, "theme:mode", false) == null)
        check(getItem(next, "theme:mode", true) == "light")
        println("KvStorageTest passed")
    } finally {
        root.deleteRecursively()
    }
}
