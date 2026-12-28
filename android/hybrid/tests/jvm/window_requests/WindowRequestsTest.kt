package exact.android.power

import android.content.ContextWrapper
import android.view.Frames
import android.view.View
import android.view.WindowManager.LayoutParams
import android.view.inspector.WindowInspector

/** The engine's answers, the scenes and the frames in the order a session gives them. */
object WindowRequestsTest {
    private const val NONE = 0
    private const val COVERED = 2
    private const val SHOWN = 3

    private class Host {
        val activity = WindowRequestActivity()
        val posts = ArrayDeque<Runnable>()
        var moving = false
        val secure get() = activity.window.decorView.secure

        init {
            WindowInspector.roots.clear()
            Frames.animations.clear()
            activity.bindWindowRequests { moving }
            activity.window.attributes.token = "app"
            WindowInspector.roots += activity.window.decorView
        }

        /** Read a scene and return what applies it, as the owner posts it. */
        fun read(next: Int): Runnable {
            val after = activity.takeCapture(next, delta = true, ahead = true, posts::add)
            return Runnable { activity.applyCapture(after) }.also(posts::add)
        }

        fun idle(next: Int, ahead: Boolean = false) {
            activity.takeCapture(next, delta = false, ahead, posts::add)
        }

        fun ui() {
            while (posts.isNotEmpty()) posts.removeFirst().run()
        }

        fun scene(next: Int) {
            read(next)
            ui()
        }

        fun opens(token: Any?, flags: Int = 0): View =
            View(LayoutParams(token, flags), windowToken = Any()).also(WindowInspector.roots::add)
    }

    private fun aRequestComesBeforeItsSceneAndEndsAfterAFrame() = with(Host()) {
        scene(NONE)
        check(!secure)
        read(SHOWN)
        check(posts.size == 2) { "the request and its scene" }
        posts.removeFirst().run()
        check(secure) { "the scene could draw before the window was secure" }
        ui()
        Frames.run()
        check(secure)
        read(NONE)
        check(posts.size == 1) { "a request ended ahead of the scene that drops the element" }
        ui()
        check(secure) { "the last frame still shows the element" }
        Frames.run()
        check(!secure)
        idle(NONE)
        check(posts.isEmpty()) { "an idle read reached the UI thread" }
    }

    private fun aChangeWithoutASceneCountsOnceNoSceneIsOnItsWay() = with(Host()) {
        scene(SHOWN)
        idle(NONE, ahead = true)
        ui()
        Frames.run()
        check(secure) { "the window still shows the scene before" }
        idle(NONE)
        ui()
        Frames.run()
        check(!secure)
        idle(SHOWN, ahead = true)
        ui()
        check(secure)
    }

    private fun aPageThatStillMovesStaysPrivate() = with(Host()) {
        scene(SHOWN)
        moving = true
        scene(COVERED)
        repeat(3) { Frames.run() }
        check(secure) { "the page that slides away" }
        moving = false
        Frames.run()
        check(!secure)
        // A finger brings the page back into view and lets go.
        moving = true
        activity.revealCapture()
        check(secure) { "a back gesture shows the page under this one" }
        Frames.run()
        moving = false
        Frames.run()
        check(!secure)
        scene(NONE)
        activity.revealCapture()
        check(!secure) { "no page asks" }
    }

    private fun aNewRequestOutlivesTheEndOfTheOneBefore() = with(Host()) {
        scene(SHOWN)
        scene(NONE)
        Frames.run(draws = false)
        check(secure) { "the window has yet to draw without the element" }
        scene(SHOWN)
        repeat(2) { Frames.run() }
        check(secure)
        scene(NONE)
        Frames.run(draws = false)
        moving = true
        activity.applyCapture(COVERED)
        activity.revealCapture()
        Frames.run()
        check(secure) { "a back gesture that began before that frame" }
        moving = false
        Frames.run()
        check(!secure)
    }

    private fun dialogsAndMenusFollowTheirActivity() = with(Host()) {
        val dialog = opens("app")
        val menu = opens(dialog.windowToken)
        val other = opens("another activity")
        val kept = opens("app", LayoutParams.FLAG_SECURE)
        scene(SHOWN)
        check(dialog.secure && menu.secure && !other.secure)
        val late = opens("app")
        ContextWrapper(ContextWrapper(activity)).secureNewWindow()
        check(late.secure) { "a dialog that opens over a private element" }
        val closed = opens("app")
        ContextWrapper(activity).secureNewWindow()
        WindowInspector.roots -= closed
        scene(NONE)
        Frames.run()
        check(!secure && !dialog.secure && !menu.secure && !late.secure)
        check(kept.secure) { "a flag that a native view set" }
        check(closed.secure) { "a closed dialog can still fade out" }
        val plain = opens("app")
        ContextWrapper(activity).secureNewWindow()
        check(!plain.secure)
        ContextWrapper(android.content.Context()).secureNewWindow()
    }

    private fun aRequestSetsTheWindowsOwnBrightness() {
        for (own in listOf(LayoutParams.BRIGHTNESS_OVERRIDE_NONE, 0.4f)) with(Host()) {
            activity.window.attributes.screenBrightness = own
            for (level in listOf(-1f, 0f, 0f, 1f, -1f, -1f, 0.5f)) {
                activity.takeBrightness(level, posts::add)
                ui()
            }
            check(activity.window.levels == listOf(0f, 1f, own, 0.5f)) { "${activity.window.levels}" }
        }
    }

    @JvmStatic fun main(args: Array<String>) {
        aRequestSetsTheWindowsOwnBrightness()
        aRequestComesBeforeItsSceneAndEndsAfterAFrame()
        aChangeWithoutASceneCountsOnceNoSceneIsOnItsWay()
        aPageThatStillMovesStaysPrivate()
        aNewRequestOutlivesTheEndOfTheOneBefore()
        dialogsAndMenusFollowTheirActivity()
    }
}
