package exact.android

import android.os.Looper
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.KeyEvent.*
import android.view.KeyboardShortcutGroup
import android.view.View
import android.view.Window
import android.widget.EditText
import android.widget.FrameLayout
import androidx.test.platform.app.InstrumentationRegistry
import exact.android.images.ImageStore
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

private const val CTRL = META_CTRL_ON or META_CTRL_LEFT_ON
private const val SHIFTED = META_SHIFT_ON or META_SHIFT_LEFT_ON
private const val ALTED = META_ALT_ON or META_ALT_LEFT_ON
private const val TAKES_KEYS = FLAG_FOCUSABLE or (1 shl 14)

/** Buttons with `aria-keyshortcuts` on a page with a field and a canvas that takes keys, and in a dialog. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36, 37], manifest = Config.NONE, qualifiers = "mdpi")
class ShortcutsTest {
    private val activity = Robolectric.buildActivity(ExactActivity::class.java).get()
    private val scene = activity.scene
    private val images = ImageStore(activity, activity.assets, HttpTransport({ error("No HTTP") }, false), { it }) {}
    private val measurer = TextMeasurer(1f)
    private val vectors = ExactVectorRenderer(activity.assets)
    private val theme = ExactThemeState()
    private val owner = OwnerGate("ShortcutsTest")
    private val pressed = mutableListOf<Int>()
    private val heard = mutableListOf<String>()
    private val press: (Long, Int, Int) -> Unit = { _, id, _ -> pressed += id }
    private val page = ExactCanvasView(
        activity, scene, measurer, images, vectors, theme, press, { _, _ -> },
        { _, id, _, _, key -> heard += "$id ${key.substringBefore('\n')}" }, {},
    )
    private val edit = EditText(activity)
    private val dialogs = ExactDialogHost(
        activity, scene, measurer, images, vectors, theme, owner,
        handleProvider = { 0L }, nowMsProvider = { 0L }, onDrainOwner = {}, onPress = press,
        onScrollReport = { _, _, _ -> }, onGestureCommit = { _, _, _, _, _, _ -> },
        onCreateSheetFieldHost = { root, canvas, active ->
            ExactFieldHost(
                activity, activity.packageName, root, scene, canvas, isSurfaceActive = active,
                onDispatchText = { _, _, _, _, _, _ -> }, onDispatchEnd = { _, _, _, _, _, _ -> },
                onDispatchFocus = { _, _, _, _ -> },
            )
        },
        onSheetLocalScroll = {}, hostCanvas = { page },
    )
    private val save = button(2, "Save", Chord(2, "s"), Chord(2, "enter"))
    private val good = button(3, "Good", Chord(0, " "), Chord(0, "g"))
    private val next = button(4, "Next", Chord(0, "arrowright"))
    private val help = button(5, "Help", Chord(0, "?"), Chord(0, "escape"))
    private val again = button(6, "Again", Chord(3, "s"), Chord(4, "arrowleft"))
    private val screen = node(7, 1, TAKES_KEYS)
    private val done = button(11, "Done", Chord(2, "s"), Chord(0, "arrowleft"), parent = 10)

    init {
        node(1, 0, 0).children = intArrayOf(2, 3, 4, 5, 6, 7, 10)
        node(10, 1, FLAG_DIALOG_ROOT).children = intArrayOf(11)
        scene.roots = intArrayOf(1)
        activity.dialogHost = dialogs
        dialogs.onActivityActiveChanged(true)
        activity.setContentView(FrameLayout(activity).apply {
            addView(page)
            addView(edit)
        })
        val size = View.MeasureSpec.makeMeasureSpec(400, View.MeasureSpec.EXACTLY)
        activity.window.decorView.run {
            measure(size, size)
            layout(0, 0, 400, 400)
        }
        page.requestFocus()
    }

    private fun node(id: Int, parent: Int, what: Int) = SceneNode(id).also {
        it.parentId = parent
        it.flags = what
        it.y = id * 10f
        it.width = 100f
        it.height = 10f
        scene.nodes[id] = it
    }

    private fun button(id: Int, name: String, vararg chords: Chord, parent: Int = 1) = node(id, parent, FLAG_PRESSABLE).also {
        it.label = name
        scene.shortcuts[it] = chords.toList()
    }

    private fun send(window: Window, key: Int, meta: Int = 0, repeat: Int = 0): Boolean {
        val down = KeyEvent(1, 1, ACTION_DOWN, key, repeat, meta, KeyCharacterMap.VIRTUAL_KEYBOARD, 0)
        // As `ExactActivity` does before the focused view hears the key.
        return scene.pressShortcut(window, down, dialogs, press) || window.superDispatchKeyEvent(down)
    }

    private fun key(key: Int, meta: Int = 0, repeat: Int = 0) = send(activity.window, key, meta, repeat)

    private fun expect(why: String, vararg ids: Int) {
        assertEquals(why, ids.toList(), pressed)
        pressed.clear()
    }

    private fun show(open: Int) {
        val tail = ByteBuffer.allocate(128).order(ByteOrder.LITTLE_ENDIAN)
        tail.putInt(ExactDialogHost.DIALOG_TAIL_MAGIC).putInt(1).putInt(10).putInt(0)
        tail.put(1).put(1).put(2).put(open.toByte()).put(GRABBER_AUTO.toByte()).putInt(0)
        repeat(4) { tail.putInt(0) }
        if (open != 0) tail.putInt(1).putInt(10) else tail.putInt(0)
        tail.flip()
        dialogs.applyTail(tail)
        dialogs.sync(false, commands = null)
        shadowOf(Looper.getMainLooper()).idle()
    }

    @After fun close() {
        show(open = 0)
        images.shutdown()
    }

    @Test fun aKeyPressesTheButtonThatNamesIt() {
        assertTrue(key(KEYCODE_S, CTRL) && key(KEYCODE_SPACE) && key(KEYCODE_DPAD_RIGHT) && key(KEYCODE_G))
        expect("each button", 2, 3, 4, 3)
        key(KEYCODE_S, CTRL or SHIFTED)
        key(KEYCODE_DPAD_LEFT, ALTED)
        expect("the modifiers count", 6, 6)
        key(KEYCODE_SLASH, SHIFTED)
        key(KEYCODE_ESCAPE)
        expect("a character that needs Shift", 5, 5)
        key(KEYCODE_G, META_CAPS_LOCK_ON)
        expect("Caps Lock", 3)
        for ((other, meta) in listOf(
            KEYCODE_S to 0, KEYCODE_G to SHIFTED, KEYCODE_SLASH to 0, KEYCODE_DPAD_RIGHT to CTRL, KEYCODE_TAB to 0,
            KEYCODE_BACK to 0, KEYCODE_S to (META_META_ON or META_META_LEFT_ON), KEYCODE_VOLUME_UP to 0,
        )) assertFalse("$other $meta", key(other, meta) && other != KEYCODE_BACK)
        expect("other keys stay with Android")
    }

    @Test fun aHeldKeyPressesOnce() {
        for (repeat in 0..3) assertTrue(key(KEYCODE_DPAD_RIGHT, repeat = repeat))
        expect("one press", 4)
    }

    @Test fun aFieldKeepsTheKeysThatEditIt() {
        assertTrue(edit.requestFocus())
        scene.shortcuts[next] = listOf(
            Chord(0, "arrowright"), Chord(0, "enter"), Chord(2, "a"), Chord(2, "z"), Chord(2, "arrowleft"), Chord(0, "tab"),
        )
        for (typed in listOf(KEYCODE_G, KEYCODE_SPACE, KEYCODE_DPAD_RIGHT, KEYCODE_ENTER, KEYCODE_TAB)) key(typed)
        key(KEYCODE_SLASH, SHIFTED)
        for (edits in listOf(KEYCODE_A, KEYCODE_Z, KEYCODE_DPAD_LEFT)) key(edits, CTRL)
        expect("the field's own keys")
        assertEquals("g ", edit.text.toString().substring(0, 2))
        assertTrue("?" in edit.text)
        assertTrue(key(KEYCODE_S, CTRL) && key(KEYCODE_ENTER, CTRL) && key(KEYCODE_ESCAPE))
        expect("chords that no field uses", 2, 2, 5)
    }

    @Test fun aFocusedCanvasHearsAKeyFirst() {
        page.focusKeys(7)
        assertTrue(key(KEYCODE_DPAD_RIGHT) && key(KEYCODE_S, CTRL))
        assertEquals(listOf("7 ArrowRight", "7 Control+s"), heard)
        expect("the canvas has the keys")
        page.commandKeys(7, blur = true)
        key(KEYCODE_DPAD_RIGHT)
        expect("no element has the keys", 4)
    }

    @Test fun onlyAButtonThatAPersonCanPressHearsItsKey() {
        val flags = next.flags
        for (hide in listOf<() -> Unit>(
            { next.flags = flags or FLAG_DISABLED }, { next.flags = flags or FLAG_COVERED }, { next.flags = 0 },
            { next.inert = true }, { next.opacity = 0f }, { next.width = 0f; next.height = 0f },
        )) {
            hide()
            assertFalse(key(KEYCODE_DPAD_RIGHT))
            next.flags = flags
            next.inert = false
            next.opacity = 1f
            next.width = 100f
        }
        expect("no button")
        scene.shortcuts[help] = listOf(Chord(2, "s"))
        key(KEYCODE_S, CTRL)
        save.flags = save.flags or FLAG_DISABLED
        key(KEYCODE_S, CTRL)
        expect("the first button on the page that can be pressed", 2, 5)
    }

    @Test fun aDialogHasTheKeysWhileItIsOpen() {
        assertFalse(key(KEYCODE_DPAD_LEFT))
        expect("a closed dialog")
        // A window that opens in touch mode has no focus of its own.
        InstrumentationRegistry.getInstrumentation().setInTouchMode(true)
        show(open = 1)
        val window = dialogs.topWindow()!!
        assertTrue("an arrow key would be spent on the focus", window.currentFocus is ExactCanvasView)
        fun dialog(key: Int, meta: Int = 0) =
            window.callback.dispatchKeyEvent(KeyEvent(1, 1, ACTION_DOWN, key, 0, meta, KeyCharacterMap.VIRTUAL_KEYBOARD, 0))
        assertTrue(dialog(KEYCODE_S, CTRL) && dialog(KEYCODE_DPAD_LEFT))
        expect("the button of the dialog", 11, 11)
        assertFalse(dialog(KEYCODE_DPAD_RIGHT))
        expect("the page behind it")
        show(open = 2)
        dialog(KEYCODE_DPAD_RIGHT)
        dialog(KEYCODE_ESCAPE)
        expect("the page behind a popover, but Escape closes the popover first", 4)
    }

    @Test fun androidListsTheShortcutsWithTheirButtons() {
        val groups = mutableListOf<KeyboardShortcutGroup>()
        next.flags = next.flags or FLAG_DISABLED
        activity.onProvideKeyboardShortcuts(groups, null, 0)
        val keys = groups.single().items.map { "${it.label} ${it.modifiers} ${if (it.keycode != 0) it.keycode else it.baseCharacter}" }
        assertEquals(
            listOf(
                "Save $META_CTRL_ON s", "Save $META_CTRL_ON $KEYCODE_ENTER", "Good 0 $KEYCODE_SPACE", "Good 0 g",
                "Help 0 ?", "Help 0 $KEYCODE_ESCAPE", "Again ${META_CTRL_ON or META_SHIFT_ON} s",
                "Again $META_ALT_ON $KEYCODE_DPAD_LEFT",
            ),
            keys,
        )
    }

    @Test fun aNodeReadsItsChords() {
        val record = ByteBuffer.allocate(32).order(ByteOrder.LITTLE_ENDIAN)
        record.put(0x26).put(2).put(2).putInt(1).put('k'.code.toByte()).put(0).putInt(1).put('/'.code.toByte()).put(0).flip()
        scene.readShortcuts(next, record)
        assertEquals("the record ends before the next one", 1, record.remaining())
        assertTrue(key(KEYCODE_K, CTRL) && key(KEYCODE_SLASH))
        expect("both chords", 4, 4)
        scene.readShortcuts(next, ByteBuffer.wrap(byteArrayOf(0)))
        assertFalse(key(KEYCODE_SLASH))
        scene.resetOnDecodeFailure()
        assertTrue("a removed node leaves nothing", scene.shortcuts.isEmpty())
    }
}
