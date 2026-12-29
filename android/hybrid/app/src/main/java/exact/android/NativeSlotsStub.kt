@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package exact.android

internal const val NATIVE_SLOTS = false
internal typealias NativeSlots = Any
internal typealias SlotCard = Any

/** The canvas and the fields of a child that the page gives to a native view. */
internal interface SlottedChild {
    val node: Int
    val within: ExactCanvasView
    val canvas: ExactCanvasView
    val fields: ExactFieldHost
    fun windowRoot(): Int
}

internal inline fun nativeSlots(
    activity: ExactActivity, page: ExactCanvasView, measurer: Any, images: Any, vectors: Any,
    makeFields: Any, noinline onScroll: () -> Unit,
): NativeSlots? = null
internal inline fun SceneState.eachSlot(act: (SlottedChild) -> Unit) {}
internal inline fun SceneState.slotOf(id: Int): SlottedChild? = null
internal inline fun SceneState.isSlotted(id: Int) = false
internal inline fun Any.assignSlots(binding: Any, failClosed: Boolean) {}
internal inline fun Any.retireSlots() {}
internal inline fun Any.resetGrowth() {}
internal inline fun Any.allowsGrowth(last: Any?, next: Any) = true
internal inline fun java.nio.ByteBuffer.revealInSlots(scene: SceneState, finalBatch: Boolean, noinline inFront: ((root: Int) -> Boolean)?) {}
internal inline fun android.view.ViewGroup.slotAt(event: android.view.MotionEvent, from: Int): Int = 0
