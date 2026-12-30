package exact.local.counter

import exact.android.ExactModuleContext
import exact.modules.exact_media.attachVideoAnalyzer
import java.util.concurrent.atomic.AtomicInteger

private class Counter : AutoCloseable {
    var frames = AtomicInteger()
    var subscription: AutoCloseable? = null

    override fun close() {
        subscription?.close()
        subscription = null
    }
}

suspend fun countFrames(context: ExactModuleContext) {
    val counter = context.service(Counter::class.java, ::Counter)
    counter.close()
    val frames = AtomicInteger()
    counter.frames = frames
    counter.subscription = attachVideoAnalyzer(context) { frames.incrementAndGet() }
}

suspend fun endCount(context: ExactModuleContext): Double {
    val counter = context.service(Counter::class.java, ::Counter)
    counter.close()
    return counter.frames.get().toDouble()
}
