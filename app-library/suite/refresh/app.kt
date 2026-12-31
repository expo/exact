import exact.app.*

class RefreshApp {
    private var n: Long = 1L

    fun readCounter(): String = "count:$n"

    suspend fun bumpOne(): String {
        n += 1L
        refresh("readCounter")
        return "bumped:$n"
    }

    suspend fun bumpAll(): String {
        n += 1L
        val handle = refresher()
        spawn {
            sleepMs(5L)
            handle.refreshAll()
        }
        return "bumped-all:$n"
    }
}

val exactApp = exactExport(::RefreshApp, "readCounter", "bumpOne", "bumpAll")
