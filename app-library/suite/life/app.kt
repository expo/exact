import exact.app.*

class LifeApp {
    suspend fun lifeStatus(): String {
        Life.events().use { }
        return when (Life.state()) {
            LifeState.FOREGROUND -> "foreground"
            LifeState.BACKGROUND -> "background"
        }
    }

    suspend fun probeBgTask(): String = try {
        Life.beginBackgroundTask("flush").use { task ->
            if (task.id == 0L) throw ExactError.code("E_BAD_TASK", "missing task id")
        }
        "life-ok"
    } catch (err: ExactError) {
        if (err.code == "E_UNSUPPORTED" && err.message.contains("background")) {
            "life-ok"
        } else {
            throw err
        }
    }
}

val exactApp = exactExport(::LifeApp, "lifeStatus", "probeBgTask")
