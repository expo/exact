import exact.app.*

class BackgroundApp {
    suspend fun scheduleWork(): String {
        val avail = Background.availability()
        val spec = Background.TaskSpec.refresh("bgTick", earliestMs = 5000L, requiresNetwork = true)
        Background.register("sync", spec)
        return "scheduled:${avail.lifetime}"
    }

    suspend fun readWork(): String =
        Files.Private.readString("bg-status.txt") ?: "pending"

    suspend fun cancelWork(): String {
        Background.unregister("sync")
        return "cancelled"
    }

    suspend fun bgTick(): String {
        Files.Private.write("bg-status.txt", "bg-done")
        return "done"
    }
}

val exactApp = exactExport(::BackgroundApp, "scheduleWork", "readWork", "cancelWork", "bgTick")
