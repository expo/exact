package exact.android

import android.content.Context
import android.content.res.AssetManager
import android.view.MotionEvent
import android.view.View
import android.view.View.MeasureSpec
import android.view.ViewGroup
import android.widget.FrameLayout
import exact.android.images.ImageStore
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** An app's view that places two Contract children in a column of its own, on the real canvas. */
object NativeSlotsTest {
    private const val CARD = 2
    private const val FIRST = 3
    private const val LAST = 4
    private const val BUTTON = 5
    private const val AFTER = 6

    /** Measures every child at [offered] and stacks them, as a column of Compose or Android does. */
    private class Column(context: Context) : ViewGroup(context) {
        var offered = 100

        fun pass() {
            var y = 0
            for (i in 0 until childCount) {
                val child = getChildAt(i)
                child.measure(MeasureSpec.makeMeasureSpec(offered, MeasureSpec.AT_MOST), MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED))
                child.layout(0, y, child.measuredWidth, y + child.measuredHeight)
                (child as SlotView).getChildAt(0).layout(0, 0, child.measuredWidth, child.measuredHeight)
                y += child.measuredHeight
            }
            layoutForTest = false
        }

        fun heights() = List(childCount) { getChildAt(it).height }
    }

    private class Card(context: Context, events: ExactNativeEvents, val takes: () -> Boolean) : ExactNativeInstance(events) {
        override val view = Column(context)
        val calls = ArrayList<List<Long>>()

        override fun setProps(props: Map<String, String>) {}

        override fun slotChange(assigned: List<ExactSlotted>) {
            calls += assigned.map { it.id }
            if (!takes()) return
            view.removeAllViews()
            for (child in assigned) view.addView(child.view)
            view.requestLayout()
        }
    }

    private class Page(takes: Boolean = true) {
        var takes = takes
        val context = Context().apply { resources.displayMetrics.density = 1f }
        val root = FrameLayout(context)
        val scene = SceneState()
        val pressed = ArrayList<Int>()
        val offers = ArrayList<Pair<Int, Int>>()
        val posted = ArrayDeque<() -> Unit>()
        val cards = ArrayList<Card>()
        val canvas = canvas()
        val host: ExactNativeViewHost

        val card get() = cards.last()
        val column get() = card.view

        private fun canvas() = ExactCanvasView(
            context, scene, TextMeasurer(1f, null, null), ImageStore(), ExactVectorRenderer(AssetManager()),
            ExactThemeState(), { _, id, _ -> pressed += id }, { _, _ -> }, { _, id, _, _, _ -> pressed += id }, {},
        )

        fun fields(box: FrameLayout, on: ExactCanvasView) = ExactFieldHost(
            context, "test", box, scene, on, { true }, null,
            { _, _, _, _, _, _ -> }, { _, _, _, _, _, _ -> }, { _, _, _, _ -> }, { false },
        )

        private fun node(id: Int, parent: Int, y: Float, h: Float, vararg children: Int) = SceneNode(id).apply {
            parentId = parent
            this.y = y
            width = 220f
            height = h
            this.children = children
            generation = 1
            scene.nodes[id] = this
        }

        init {
            canvas.setSizeForTest(400, 700)
            root.addView(canvas)
            node(1, 0, 0f, 700f, CARD, AFTER)
            node(CARD, 1, 50f, 200f, FIRST, LAST).kind = KIND_NATIVE_VIEW
            node(FIRST, CARD, 0f, 88f, BUTTON).flags = FLAG_DIALOG_ROOT
            node(LAST, CARD, 88f, 25f).flags = FLAG_DIALOG_ROOT
            button(BUTTON, FIRST, 88f, "Add")
            button(AFTER, 1, 40f, "After").y = 300f
            scene.roots = intArrayOf(1)
            scene.nativeViewIds = hashSetOf(CARD)
            scene.slots = NativeSlots(
                makeCanvas = { child ->
                    canvas().apply {
                        renderRootOverride = child.node
                        passThroughUnclaimedTouches = true
                    }
                },
                makeFields = { child -> fields(child.view, child.canvas) },
                offer = { child, width, _ ->
                    offers += child.node to width
                    // The engine keeps the shape of the first child and the height of the other.
                    val row = scene.nodes.getValue(child.node)
                    row.width = if (width == 0) 220f else width.toFloat()
                    if (child.node == FIRST) {
                        row.height = row.width * 0.4f
                        scene.nodes.getValue(BUTTON).apply { this.width = row.width; height = row.height }
                    }
                    update()
                },
                post = posted::addLast,
            )
            val page = this
            host = ExactNativeViewHost(
                context = context, packageName = "dev.exact.test", rootLayout = root, scene = scene,
                canvasView = canvas, onNativeEvent = { _, _, _, _, _ -> },
                moduleFactory = { module ->
                    object : ExactModule(module) {
                        override val views = mapOf(
                            "glass-card" to ExactNativeFactory { _, _, events -> Card(page.context, events) { page.takes }.also(cards::add) },
                        )
                    }
                },
                moduleContext = ExactModuleContext(
                    androidContext = context, postDelayedHook = { _, _ -> }, removeCallbacksHook = {},
                    scheduleFrameHook = {}, cancelFrameHook = {}, postMainHook = { it() },
                ),
            )
            val tag = "glass-card"
            host.applyTail(ByteBuffer.allocate(64).order(ByteOrder.LITTLE_ENDIAN).apply {
                putInt(NATIVE_VIEW_TAIL_MAGIC).put(1.toByte()).putInt(0).putInt(1)
                putInt(CARD).putInt(tag.length).put(tag.toByteArray()).putInt(2).put("{}".toByteArray())
                flip()
            }, deltaWhole = true)
            update()
        }

        private fun button(id: Int, parent: Int, height: Float, name: String) = node(id, parent, 0f, height).apply {
            kind = KIND_PRESSABLE
            flags = FLAG_PRESSABLE
            role = ROLE_BUTTON
            label = name
        }

        fun update() {
            scene.nativeViewLayoutSeq++
            scene.nativeViewTopologySeq++
            host.sync(failClosed = true)
            canvas.onSceneUpdated()
        }

        /** Runs layouts and what they post until none is left, and returns how many layouts it took. */
        fun settle(): Int {
            var passes = 0
            while (column.layoutForTest || posted.isNotEmpty()) {
                check(passes < 6) { "the layout never settles" }
                column.pass()
                passes++
                while (posted.isNotEmpty()) posted.removeFirst()()
            }
            return passes
        }

        fun slot(id: Int) = scene.slots!!.shown.getValue(id)
    }

    private fun touch(view: View, action: Int, x: Int, y: Int): Boolean {
        val event = MotionEvent.obtain(1L, 20L, action, x.toFloat(), y.toFloat(), 0)
        return view.dispatchTouchEvent(event).also { event.recycle() }
    }

    private fun same(actual: Any?, expected: Any?, what: String) =
        check(actual == expected) { "$what: expected $expected, got $actual" }

    /** The children take the width of the card and it the height they answer with. */
    private fun measures() = Page().run {
        val first = (1L shl 32) + FIRST
        val last = (1L shl 32) + LAST
        same(card.calls, listOf(listOf(first, last)), "children")
        same(settle(), 2, "layouts for the first width")
        same(column.heights(), listOf(40, 25), "heights at 100")
        same(offers, listOf(FIRST to 100, LAST to 100), "offered widths")
        column.offered = 200
        column.requestLayout()
        same(settle(), 2, "layouts for another width")
        same(column.heights(), listOf(80, 25), "heights at 200")
        column.requestLayout()
        same(settle(), 1, "layouts at the same width")
        same(offers.size, 4, "offers")

        // Compose measures at more than one width in a pass. Only the last one counts.
        val view = slot(FIRST).view
        for (width in listOf(200, 150, 200)) view.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), 0)
        while (posted.isNotEmpty()) posted.removeFirst()()
        same(offers.size, 4, "offers after a pass that ended at the same width")
        view.measure(MeasureSpec.makeMeasureSpec(200, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(30, MeasureSpec.AT_MOST))
        same(view.measuredHeight, 30, "a height that the card limits")
    }

    private fun presses() = Page().run {
        settle()
        val view = slot(FIRST).view
        check(touch(view, MotionEvent.ACTION_DOWN, 20, 20)) { "the button left its touch to the card" }
        touch(view, MotionEvent.ACTION_UP, 20, 20)
        same(pressed, listOf(BUTTON), "presses")
        check(!touch(slot(LAST).view, MotionEvent.ACTION_DOWN, 20, 10)) { "a child without a control took the touch of the card" }
        same(canvas.hitTest(20f, 60f).pressableId, 0, "the page's own hit")
    }

    /** A list in a child keeps the drag from the card and the page. */
    private fun scrolls() = Page().run {
        scene.nodes.getValue(FIRST).apply {
            flags = flags or FLAG_SCROLLS
            contentHeight = 500f
        }
        update()
        settle()
        var kept = 0
        val slot = slot(FIRST)
        (slot.view.parent as ViewGroup).removeView(slot.view)
        val parent = object : FrameLayout(context) {
            override fun requestDisallowInterceptTouchEvent(disallowIntercept: Boolean) {
                if (disallowIntercept) kept++
            }
        }
        slot.view.removeView(slot.canvas)
        parent.addView(slot.canvas)
        touch(slot.canvas, MotionEvent.ACTION_DOWN, 20, 35)
        touch(slot.canvas, MotionEvent.ACTION_MOVE, 20, 34)
        same(kept, 0, "claims before the finger moves")
        touch(slot.canvas, MotionEvent.ACTION_MOVE, 20, 5)
        check(kept > 0) { "the card can take the drag" }
        check(scene.nodes.getValue(FIRST).scrollY > 0f) { "the list stayed" }
        same(pressed, emptyList<Int>(), "presses after a drag")
    }

    /** A screen reader finds the button in the child and not in the page. */
    private fun reads() = Page().run {
        settle()
        fun names(view: ExactCanvasView): List<Any?> {
            view.onSceneUpdated()
            return view.accessibilityNodeProvider!!.createAccessibilityNodeInfo(View.NO_ID)!!.childrenForTest
        }
        same(names(canvas), listOf(AFTER), "the page's nodes")
        same(names(slot(FIRST).canvas), listOf(BUTTON), "the child's nodes")
        val order = ArrayList<View>()
        card.view.addChildrenForAccessibility(order)
        same(order.filterIsInstance<ExactCanvasView>(), listOf(slot(FIRST).canvas, slot(LAST).canvas), "order in the card")
    }

    private fun changes() = Page().run {
        settle()
        val kept = slot(LAST).view
        scene.nodes.getValue(CARD).children = intArrayOf(LAST, FIRST)
        update()
        same(card.calls.last().map { it.toInt() }, listOf(LAST, FIRST), "children in another order")
        check(slot(LAST).view === kept && column.getChildAt(0) === kept) { "a moved child lost its view" }
        scene.nodes.getValue(CARD).children = intArrayOf(LAST)
        scene.nodes.remove(FIRST)
        scene.nodes.remove(BUTTON)
        update()
        same(card.calls.last().map { it.toInt() }, listOf(LAST), "children after one left")
        same(scene.slots!!.shown.keys.toList(), listOf(LAST), "shown children")
        same(column.childCount, 1, "views after one left")
        val calls = card.calls.size
        update()
        same(card.calls.size, calls, "calls without a change")
        scene.nodes.getValue(LAST).generation = 2
        update()
        same(card.calls.last(), listOf((2L shl 32) + LAST), "a replaced child")
        check(slot(LAST).view !== kept && kept.parent == null) { "a replaced child kept the old view" }
        host.onDestroy()
        check(scene.slots!!.shown.isEmpty()) { "a removed card keeps its children" }
    }

    /** The view of the child holds a field in it, at its place in the child. The page leaves it alone. */
    private fun fields() = Page().run {
        settle()
        val node = scene.nodes.getValue(BUTTON).apply {
            kind = KIND_FIELD
            x = 10f
            y = 20f
            width = 60f
            height = 15f
        }
        scene.editableIds += BUTTON
        val slot = slot(FIRST)
        for (other in listOf(fields(root, canvas), slot(LAST).fields)) {
            other.sync(false)
            check(other.bindings.isEmpty()) { "another view shows the field" }
        }
        val edit = GrowingEditText(context)
        slot.view.addView(edit, FrameLayout.LayoutParams(0, 0))
        slot.fields.bindings[BUTTON] = slot.fields.FieldBinding(BUTTON, edit, null)
        for (y in listOf(20, 24)) {
            node.y = y.toFloat()
            canvas.layoutFrame()
            val place = edit.layoutParams as FrameLayout.LayoutParams
            same(listOf(place.leftMargin, place.topMargin), listOf(10, y), "place of the field")
        }
        check(scene.slotOf(BUTTON) === slot && scene.slotOf(AFTER) == null) { "commands find the wrong fields" }
    }

    /** Without `slotChange` in the app the children still show, and the card can take them later. */
    private fun stacks() = Page(takes = false).run {
        val views = listOf(FIRST, LAST).map { slot(it).view }
        val container = views[0].parent as ExactNativeContainer
        same(container.indexOfChild(views[1]), 2, "place over the card")
        same((views[1].layoutParams as FrameLayout.LayoutParams).topMargin, 88, "top of the second child")
        same(offers, emptyList<Pair<Int, Int>>(), "widths of children that the card did not take")
        views[0].getChildAt(0).setSizeForTest(220, 88)
        touch(container, MotionEvent.ACTION_DOWN, 20, 20)
        touch(container, MotionEvent.ACTION_UP, 20, 20)
        same(pressed, listOf(BUTTON), "presses over the card")
        takes = true
        scene.nodes.getValue(CARD).children = intArrayOf(LAST, FIRST)
        update()
        check(views.all { it.parent === column }) { "the card did not get its children" }
    }

    /** A card that grows with each answer at one width stops. */
    private fun grows() = Page().run {
        settle()
        val binding = host.bindings.getValue(CARD)
        val sizes = listOf(100f, 110f, 120f, 130f).map { Triple(220f, it, null as Float?) }
        same(
            sizes.zipWithNext { a, b -> binding.allowsGrowth(a, b) }, listOf(true, false, false),
            "growth",
        )
        check(binding.allowsGrowth(sizes[1], Triple(200f, 150f, null))) { "another width keeps the old limit" }
        check(binding.allowsGrowth(sizes[1], sizes[0])) { "a card cannot shrink" }
    }

    @JvmStatic
    fun main(args: Array<String>) {
        measures()
        presses()
        scrolls()
        reads()
        changes()
        fields()
        stacks()
        grows()
        println("NativeSlotsTest passed")
    }
}
