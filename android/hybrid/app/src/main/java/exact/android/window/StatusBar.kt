package exact.android

import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Path
import android.graphics.Point
import android.graphics.Rect
import android.graphics.Region
import android.os.Build
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import java.nio.ByteBuffer
import java.util.WeakHashMap
import kotlin.math.roundToInt

internal const val STATUS_BAR_STYLE = true

open class StatusHost : PlacementOwner() {
    internal val icons = HashMap<SceneNode, Boolean>()
    internal var navigationIcons: MutableMap<SceneNode, Boolean>? = null
    /** Whether the status bar over a sheet that can reach the top of the screen needs light icons. */
    internal val sheets = WeakHashMap<ExactCanvasView, Boolean>()
    internal var projection: StatusProjection? = null

    internal fun removeStatus(node: SceneNode) {
        icons.remove(node)
        navigationIcons?.remove(node)
    }

    internal fun readStatus(node: SceneNode, buf: ByteBuffer) {
        if (buf.get(buf.position()).toInt() in 0x40..0x41) {
            icons[node] = buf.get().toInt() == 0x41
        } else icons.remove(node)
        if (buf.hasRemaining() && buf.get(buf.position()).toInt() in 0x42..0x43) {
            val requests = navigationIcons ?: HashMap<SceneNode, Boolean>().also { navigationIcons = it }
            requests[node] = buf.get().toInt() == 0x43
        } else navigationIcons?.remove(node)
    }
}

internal fun SceneState.suitStatus(sheet: ExactCanvasView, light: Boolean?) {
    val was = if (light == null) sheets.remove(sheet) else sheets.put(sheet, light)
    if (was != light) sheet.invalidate()
}

@Suppress("DEPRECATION")
internal fun SceneState.applyStatus(view: ExactCanvasView, paint: CanvasPrimitives) {
    var status = view.isDarkMode
    var navigation = view.isDarkMode
    val page = view.renderRootOverride == 0
    if (!page) {
        // Dialogs own separate windows. The sheet chooses its buttons from the card and backdrop.
        status = icons[nodeById(view.renderRootOverride)] ?: sheets[view] ?: status
    } else if (icons.isNotEmpty() || !navigationIcons.isNullOrEmpty()) {
        val insets = view.rootWindowInsets ?: return
        val probe = projection ?: StatusProjection().also { projection = it }
        if (icons.isNotEmpty()) {
            val top = if (Build.VERSION.SDK_INT >= 30) insets.getInsets(WindowInsets.Type.statusBars()).top else insets.stableInsetTop
            status = probe.resolve(this, view, paint, top) ?: status
        }
        navigationIcons?.takeIf { it.isNotEmpty() }?.let {
            navigation = probe.navigation(it, this, view, paint, insets) ?: navigation
        }
    }
    val legacy = Build.VERSION.SDK_INT < 30
    val top = if (legacy) View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR else WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
    val buttons = when {
        !page -> 0
        legacy -> View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
        else -> WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
    }
    val mask = top or buttons
    val flags = (if (status) 0 else top) or (if (navigation) 0 else buttons)
    if (legacy) {
        val decor = view.rootView
        val current = decor.systemUiVisibility
        if (current and mask != flags) decor.systemUiVisibility = (current and mask.inv()) or flags
    } else {
        val controller = view.windowInsetsController ?: return
        if (controller.systemBarsAppearance and mask != flags) controller.setSystemBarsAppearance(flags, mask)
    }
}

// Carry only declaring shapes up to the window. Reuse the painter's exact padding and
// corner clips, including the second intersection when an inset radius exceeds the box.
internal class StatusProjection : Canvas() {
    private val shape = Path()
    private val rect = Path()
    private val matrix = Matrix()
    private val band = Region()
    private val bounds = Rect()
    private val origin = Point()
    private val visible = Region()
    private var chain = ArrayList<SceneNode>()
    private var winner = ArrayList<SceneNode>()

    override fun clipPath(path: Path): Boolean = shape.op(path, Path.Op.INTERSECT) && !shape.isEmpty

    override fun clipRect(left: Float, top: Float, right: Float, bottom: Float): Boolean {
        rect.rewind()
        if (right > left && bottom > top) rect.addRect(left, top, right, bottom, Path.Direction.CW)
        return clipPath(rect)
    }

    fun resolve(scene: SceneState, view: ExactCanvasView, paint: CanvasPrimitives, statusHeight: Int): Boolean? {
        band.set(0, 0, view.width, (statusHeight - view.top).coerceAtLeast(1))
        return resolveBand(scene.icons, scene, view, paint)
    }

    @Suppress("DEPRECATION")
    fun navigation(requests: Map<SceneNode, Boolean>, scene: SceneState, view: ExactCanvasView, paint: CanvasPrimitives, insets: WindowInsets): Boolean? {
        if (!view.getGlobalVisibleRect(bounds, origin)) return null
        // On Android 10 the system window inset can include the keyboard. The stable inset excludes it.
        val bars = if (Build.VERSION.SDK_INT >= 30) insets.getInsets(WindowInsets.Type.navigationBars()) else insets.stableInsets
        // Include one adjacent pixel only when the canvas ends exactly at the inset.
        val root = view.rootView
        when {
            bars.bottom > 0 -> {
                val top = root.height - bars.bottom
                bounds.top = maxOf(bounds.top, if (bounds.bottom == top) top - 1 else top)
            }
            bars.left > 0 -> {
                val right = bars.left
                bounds.right = minOf(bounds.right, if (bounds.left == right) right + 1 else right)
            }
            bars.right > 0 -> {
                val left = root.width - bars.right
                bounds.left = maxOf(bounds.left, if (bounds.right == left) left - 1 else left)
            }
            else -> return null
        }
        if (bounds.isEmpty) return null
        bounds.offset(-origin.x, -origin.y)
        band.set(bounds)
        return resolveBand(requests, scene, view, paint)
    }

    private fun resolveBand(requests: Map<SceneNode, Boolean>, scene: SceneState, view: ExactCanvasView, paint: CanvasPrimitives): Boolean? {
        var light: Boolean? = null
        for ((node, request) in requests) {
            chain.clear()
            if (intersects(node, scene, view, paint) && laterThanWinner(scene)) {
                light = request
                val previous = winner
                winner = chain
                chain = previous
            }
        }
        chain.clear()
        winner.clear()
        return light
    }

    // Compare at the first split in canvas order. Children paint over their parent.
    private fun laterThanWinner(scene: SceneState): Boolean {
        var a = chain.lastIndex
        var b = winner.lastIndex
        var order = scene.roots
        while (a >= 0 && b >= 0) {
            val next = chain[a--]
            val prior = winner[b--]
            if (next !== prior) return order.indexOf(next.id) > order.indexOf(prior.id)
            order = next.children
        }
        return b < 0
    }

    /** A box that fades in or out takes the icons, or gives them up, halfway. It keeps them between two visible opacities. */
    private fun shows(node: SceneNode, sample: GestureController.TransformState?, from: Float): Boolean {
        val drawn = sample.drawnOpacity(node.opacity)
        val full = when {
            node.opacity <= 0f -> if (from > 0f) from else 1f
            from > 0f -> minOf(from, node.opacity)
            else -> node.opacity
        }
        return drawn > 0f && drawn >= full / 2
    }

    private fun intersects(start: SceneNode, scene: SceneState, view: ExactCanvasView, paint: CanvasPrimitives): Boolean {
        val d = paint.density
        var n = start
        while (true) {
            val sample = view.gestureTransform(n.id)
            if (n.isCovered || n.isDialogRoot || n.id == view.hiddenReorderRowId() ||
                !shows(n, sample, view.gestures.fadesFrom(n.id))
            ) return false
            val gt = sample?.takeIf { it.hasNonIdentity() }
            if (gt != null && gt.collapsed) return false
            val w = n.shownWidth * d
            val h = sample.heightOr(n.shownHeight) * d
            chain.add(n)
            if (n === start) {
                if (w <= 0f || h <= 0f) return false
                shape.set(paint.roundPath(n, w, h))
            } else {
                if (n.isScrollable) {
                    shape.offset(-(scene.shownScrollX(n) * d).roundToInt().toFloat(), -(scene.shownScrollY(n) * d).roundToInt().toFloat())
                    if (!clipRect(0f, 0f, w, h)) return false
                }
                val rounded = n.radiusTL > 0f || n.radiusTR > 0f || n.radiusBL > 0f || n.radiusBR > 0f
                if (n.clipEnabled && (!n.isScrollable || rounded)) paint.clipChildren(this, n, w, h, rounded)
            }
            val col = scene.columnOf(n.id)
            if (col != null && col.colW > 0 && !clipRect(0f, 0f, col.colW * d, maxOf(h, view.height.toFloat()))) return false
            if (gt != null) {
                matrix.setScale(gt.scale, gt.scaleY, w / 2, h / 2)
                matrix.postRotate(gt.rotateDeg, w / 2, h / 2)
                shape.transform(matrix)
            }
            shape.offset(
                (n.shownX + scene.transforms.dx(n) + (col?.colX ?: 0f) + (gt?.tx ?: 0f)) * d,
                (n.shownY + scene.transforms.dy(n) + (gt?.ty ?: 0f)) * d,
            )
            if (n.parentId == 0) return n.id in scene.roots && visible.setPath(shape, band)
            n = scene.nodeById(n.parentId) ?: return false
        }
    }
}
