package exact.android

import dev.exact.shell.ExactWorldSurface
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

internal const val EXACT_NATIVE_VIEWS_ENABLED = false
class ExactCanvasView {
    var passThroughUnclaimedTouches = false
    val scene = SceneState()
    val density = 1f
    val x = 0f
    val y = 0f
    fun gestureTransform(id: Int) = Unit
}
class SceneState { val nodes = emptyMap<Int, SceneNode>() }
class SceneNode(val generation: Int, val shownWidth: Float, val shownHeight: Float)
class FieldPlacement {
    val scale = 1f
    val scaleY = 1f
    val x = 0f
    val y = 0f
    val alpha = 1f
    fun resolve(scene: SceneState, node: SceneNode, root: Int, d: Float, transform: (Int) -> Unit) = false
}
class KeyCanvas
interface MotionOwner

object WorldMotionTest {
    @JvmStatic fun main(args: Array<String>) {
        System.load(args[0])
        val plan = File(args[1]).readBytes()
        for ((sensor, expected) in listOf(true to "granted", false to "unavailable", null to "failed")) {
            val app = Native.appCreate(plan)
            val waker = object : AuthFenceWaker { override fun onAuthFenceWake() {} }
            val session = Native.createInApp(
                app, 1, true, false, "/", null, null, 390f, 844f, 16f, 0f, 0f, 0f, 0f, true, Measurer, waker,
            )
            check(session != 0L)
            var revision = 0L
            fun drain() = buildString {
                while (true) {
                    val bytes = Native.takeDelta(session) ?: break
                    val delta = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
                    revision = delta.long
                    check(Native.acknowledgeDelta(session, Native.inFlightSeq(session), revision, delta.int))
                    append(String(bytes, Charsets.ISO_8859_1))
                }
            }
            val host = ExactWorldHost()
            if (sensor != null) {
                val field = host.javaClass.getDeclaredField("surface")
                field.isAccessible = true
                field.set(host, ExactWorldSurface(sensor))
            }
            check("waiting" in drain())
            check(Native.press(session, revision, args[2].toInt(), args[3].toInt(), 1))
            check(!host.answerMotion(session))
            check(expected in drain()) { "Expected $expected for sensor $sensor" }
            Native.destroy(session)
            Native.appDestroy(app)
        }
    }
}
