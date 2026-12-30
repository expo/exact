@file:Suppress("UNUSED_PARAMETER")
package exact.android

import java.nio.ByteBuffer

internal const val LIST_TRANSITIONS = false

internal typealias MotionProgram = String
internal typealias ListMotion = String
internal inline val CanvasMotion.keyframes get() = program
internal val CanvasMotion.list: ListMotion? get() = null
internal val ListMotion.functions get() = this

@Suppress("NOTHING_TO_INLINE")
internal inline fun SceneState.readProgram(buf: ByteBuffer, style: Int, keyframes: String?) = keyframes

internal fun setList(handle: Long, key: Long, list: ListMotion?, now: Double, animate: Boolean) = Unit
