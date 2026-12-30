package exact.android

import android.view.View
import android.view.ViewTreeObserver
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** Whether an action can ask what is at a point of the window. */
internal const val LAYER_PLACES = true

internal object LayerNative {
    /** Takes a node, its generation and its corner in the page for each layer, from the back. */
    @JvmStatic external fun show(handle: Long, layers: ByteArray)
}

/** Look where this sheet or popover stands before each frame that it or the page draws. */
internal fun ExactDialogHost.followPlace(canvas: ExactCanvasView) {
    val page = hostCanvas()
    val look = object : ViewTreeObserver.OnPreDrawListener {
        override fun onPreDraw(): Boolean {
            tellPlaces()
            if (presented.values.none { it.sheetCanvas === canvas }) {
                page.viewTreeObserver.removeOnPreDrawListener(this)
            }
            return true
        }
    }
    canvas.viewTreeObserver.addOnPreDrawListener(look)
    page.viewTreeObserver.addOnPreDrawListener(look)
}

/** Tell the engine where the sheets and popovers stand in the page, if that has changed. */
internal fun ExactDialogHost.tellPlaces() {
    if (presented.isEmpty() && places == null) return
    val page = hostCanvas()
    val rows = placeRows(page, page.density, presented.values.mapNotNull { held ->
        held.sheetCanvas?.let { Triple(held.spec.node, held.spec.generation, it) }
    })
    if (rows.contentEquals(places ?: ByteArray(0))) return
    places = rows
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
