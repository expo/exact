import exact.app.*

class TimersApp {
    suspend fun waitFor(ms: Double): String {
        val want = if (ms > 0.0) ms.toLong() else 0L
        val t0 = ExactInstant.now()
        sleepMs(want)
        if (t0.elapsedMilliseconds() < want) {
            throw ExactError.code("E_EARLY", "timer fired before its deadline")
        }
        return "slept:$want"
    }

    suspend fun raceTimeout(): String = try {
        withTimeoutMs(50L) {
            sleepMs(5000L)
        }
        "finished"
    } catch (_: ExactTimeoutException) {
        "timed-out"
    }

    suspend fun checkClock(): String {
        val wall0 = nowMs()
        val t0 = ExactInstant.now()
        val a = randomBytes(16)
        sleepMs(10L)
        val b = randomBytes(16)
        return if (wall0 > 1_600_000_000_000L && t0.elapsedMilliseconds() >= 10L && !a.contentEquals(b)) {
            "clock-ok"
        } else {
            "clock-bad"
        }
    }
}

val exactApp = exactExport(::TimersApp, "waitFor", "raceTimeout", "checkClock")
