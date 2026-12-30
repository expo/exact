package exact.android

import java.nio.ByteBuffer

internal const val LIST_TRANSITIONS = true

internal data class ListMotion(val functions: String, val timing: CanvasTiming?)
internal data class MotionProgram(val keyframes: String?, val list: ListMotion?)

internal val CanvasMotion.keyframes get() = program?.keyframes
internal val CanvasMotion.list get() = program?.list

internal fun SceneState.readProgram(buf: ByteBuffer, style: Int, keyframes: String?): MotionProgram? {
    val list = if (style and 1024 != 0) {
        val clock = if (style and NONE == 0) buf.readTiming() else null
        ListMotion(readUtf8(buf), clock)
    } else null
    return if (keyframes == null && list == null) null else MotionProgram(keyframes, list)
}

private object ListNative {
    @JvmStatic external fun observe(
        handle: Long, node: Long, text: String, curve: Int, duration: Double, delay: Double,
        p1: Double, p2: Double, p3: Double, p4: Double, now: Double,
    ): Boolean
}

internal fun setList(handle: Long, key: Long, list: ListMotion?, now: Double, animate: Boolean) {
    val t = list?.timing.takeIf { animate }
    check(ListNative.observe(handle, key, list?.functions.orEmpty(), t?.curve ?: -1,
        t?.duration?.toDouble() ?: 0.0, t?.delay?.toDouble() ?: 0.0, t?.p1?.toDouble() ?: 0.0,
        t?.p2?.toDouble() ?: 0.0, t?.p3?.toDouble() ?: 0.0, t?.p4?.toDouble() ?: 0.0, now))
}
