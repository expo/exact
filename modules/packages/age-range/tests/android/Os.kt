package android.os

class Looper {
    companion object {
        @JvmStatic fun getMainLooper() = Looper()
        @JvmStatic fun myLooper() = getMainLooper()
    }
}

open class Handler(looper: Looper) {
    fun postDelayed(task: Runnable, delay: Long): Boolean = error("Unexpected timer")
    fun removeCallbacks(task: Runnable) = Unit
    fun post(task: Runnable): Boolean {
        task.run()
        return true
    }
}
