package exact.android

import android.view.View
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** Whether an action can ask what is at a point of the window. */
internal const val LAYER_PLACES = true

internal object LayerNative {
    /** Takes a node, its generation and its corner in the page for each layer, from the back. */
    @JvmStatic external fun show(handle: Long, layers: ByteArray)
}

/** Tell the engine when the window has moved this sheet or popover, before the frame that shows it. */
internal fun ExactDialogHost.followPlace(canvas: ExactCanvasView) {
    val last = IntArray(2) { Int.MIN_VALUE }
    val now = IntArray(2)
    canvas.viewTreeObserver.addOnPreDrawListener {
        canvas.getLocationOnScreen(now)
        if (!now.contentEquals(last)) {
            now.copyInto(last)
            tellPlaces()
        }
        true
    }
}

internal fun ExactDialogHost.tellPlaces() {
    val page = hostCanvas()
    val rows = placeRows(page, page.density, presented.values.mapNotNull { held ->
        held.sheetCanvas?.let { Triple(held.spec.node, held.spec.generation, it) }
    })
    owner.execute {
        val handle = handleProvider()
        if (handle != 0L) LayerNative.show(handle, rows)
    }
}

/** A layer that has no size yet has no place either. */
internal fun placeRows(page: View, density: Float, layers: List<Triple<Int, Int, View>>): ByteArray {
    val shown = layers.filter { it.third.width > 0 }
    val rows = ByteBuffer.allocate(shown.size * 16).order(ByteOrder.LITTLE_ENDIAN)
    val origin = IntArray(2).also(page::getLocationOnScreen)
    val at = IntArray(2)
    for ((node, generation, view) in shown) {
        view.getLocationOnScreen(at)
        rows.putInt(node).putInt(generation)
        for (i in 0..1) rows.putFloat((at[i] - origin[i]) / density)
    }
    return rows.array()
}
