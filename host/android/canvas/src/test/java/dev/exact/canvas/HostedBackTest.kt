package dev.exact.canvas

import android.content.Intent
import android.os.Handler
import android.os.Looper
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.window.Dialog
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.util.ReflectionHelpers
import java.time.Duration
import java.util.concurrent.FutureTask

/**
 * Verifies consecutive hosted `BackHandler` presses and top-window Compose `Dialog`
 * routing through `dispatchHostedBack` + `awaitHostedBackFrame` under Compose's
 * production `WindowRecomposer` (`AndroidUiFrameClock` backed by `Choreographer`),
 * without `createEmptyComposeRule()` replacing the frame clock.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE, shadows = [HeadlessLaunchTest.Host::class, AuthTest.Environment::class])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class HostedBackTest {
    @Test fun consecutiveAgentBacksWaitForComposeRecompositionBeforeSecondPress() {
        Exact.owner = null; Exact.reader = null; Exact.live = true; Exact.unshown = false
        HeadlessLaunchTest.Host.backTargets = intArrayOf(1, 1, 1)
        AuthTest.Environment.values.clear()
        val controller = Robolectric.buildActivity(
            ComposeModuleTest.Reader::class.java,
            Intent().putExtra("owner", "0").putExtra("asyncboot", "0").putExtra("splashfade", "1").putExtra("warmlaunch", "0"),
        )
        try {
            controller.create().start().resume().visible()
            val activity = controller.get()
            val requests = ReflectionHelpers.getField<Requests>(activity, "requests")
            requests.perform(intArrayOf(5, 0, 1, 1))
            activity.mount()

            val level = mutableStateOf(1)
            activity.module.view.setContent {
                BackHandler(enabled = level.value > 0) { level.value-- }
                BasicText("level ${level.value}")
            }
            val mainLooper = Shadows.shadowOf(Looper.getMainLooper())
            repeat(3) {
                mainLooper.idle()
                mainLooper.idleFor(Duration.ofMillis(16))
            }

            val mainHandler = Handler(Looper.getMainLooper())
            val runOnMain: (() -> HostedBackResult) -> HostedBackResult = { work ->
                val task = FutureTask(work)
                mainHandler.post(task)
                task.get()
            }
            val outcomes = arrayOfNulls<HostedBackResult>(2)
            val worker = Thread {
                outcomes[0] = dispatchHostedBack(runOnMain, { awaitHostedBackFrame(1_000L) }, carried = true, hasOwner = true)
                outcomes[1] = dispatchHostedBack(runOnMain, { awaitHostedBackFrame(1_000L) }, carried = true, hasOwner = true)
            }
            worker.start()
            val deadline = System.nanoTime() + 5_000_000_000L
            // Pump Robolectric's paused main looper and 16 ms Choreographer frames while the worker waits.
            while (worker.isAlive && System.nanoTime() < deadline) {
                mainLooper.idle()
                mainLooper.idleFor(Duration.ofMillis(16))
                Thread.sleep(5)
            }
            worker.join(1_000L)
            assertFalse("worker timed out", worker.isAlive)
            assertEquals(HostedBackResult(HostedBackKind.Handled), outcomes[0])
            assertEquals(HostedBackResult(HostedBackKind.PassThrough), outcomes[1])
            assertEquals(0, level.value)

            // When no Choreographer frame arrives before timeout, report Failed rather than claiming Handled.
            level.value = 1
            repeat(3) {
                mainLooper.idle()
                mainLooper.idleFor(Duration.ofMillis(16))
            }
            val timedOut = dispatchHostedBack({ it() }, { awaitHostedBackFrame(20L) }, carried = true, hasOwner = true)
            assertEquals(HostedBackKind.Failed, timedOut.kind)
        } finally {
            controller.pause().stop().destroy()
            Shadows.shadowOf(Looper.getMainLooper()).idle()
            Exact.live = false
            Exact.reader = null
            Exact.owner = null
        }
    }

    @Test fun agentBackTargetsOpenComposeDialogInsteadOfBackgroundActivityHandler() {
        Exact.owner = null; Exact.reader = null; Exact.live = true; Exact.unshown = false
        HeadlessLaunchTest.Host.backTargets = intArrayOf(1, 1, 1)
        AuthTest.Environment.values.clear()
        val controller = Robolectric.buildActivity(
            ComposeModuleTest.Reader::class.java,
            Intent().putExtra("owner", "0").putExtra("asyncboot", "0").putExtra("splashfade", "1").putExtra("warmlaunch", "0"),
        )
        try {
            controller.create().start().resume().visible()
            val activity = controller.get()
            val requests = ReflectionHelpers.getField<Requests>(activity, "requests")
            requests.perform(intArrayOf(5, 0, 1, 1))
            activity.mount()

            var bgHits = 0
            var dialogHits = 0
            val showDialog = mutableStateOf(true)
            activity.module.view.setContent {
                BackHandler(enabled = true) { bgHits++ }
                BasicText("background")
                if (showDialog.value) {
                    Dialog(onDismissRequest = { showDialog.value = false }) {
                        BackHandler(enabled = true) { dialogHits++ }
                        BasicText("dialog")
                    }
                }
            }
            val mainLooper = Shadows.shadowOf(Looper.getMainLooper())
            repeat(5) {
                mainLooper.idle()
                mainLooper.idleFor(Duration.ofMillis(16))
            }

            val res = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            assertEquals(HostedBackResult(HostedBackKind.Handled), res)
            assertEquals("dialog BackHandler must run once", 1, dialogHits)
            assertEquals("background activity BackHandler must not run behind dialog", 0, bgHits)

            // Dismiss the Compose dialog and verify native AlertDialogs receive KEYCODE_BACK
            // directly (dismissing when cancelable, absorbing when non-cancelable) without
            // falling through to the background handler or underlying Exact route.
            showDialog.value = false
            repeat(3) {
                mainLooper.idle()
                mainLooper.idleFor(Duration.ofMillis(16))
            }
            val cancelable = android.app.AlertDialog.Builder(activity)
                .setMessage("Close me")
                .setCancelable(true)
                .create()
            cancelable.show()
            mainLooper.idle()
            val cancelRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            mainLooper.idle()
            assertEquals(HostedBackResult(HostedBackKind.Handled), cancelRes)
            assertFalse("cancelable AlertDialog must dismiss on agent Back", cancelable.isShowing)
            assertEquals("background BackHandler must not run behind cancelable dialog", 0, bgHits)

            val blocked = android.app.AlertDialog.Builder(activity)
                .setMessage("Locked")
                .setCancelable(false)
                .create()
            blocked.show()
            mainLooper.idle()
            val blockedRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            mainLooper.idle()
            assertEquals(HostedBackResult(HostedBackKind.Handled), blockedRes)
            org.junit.Assert.assertTrue("non-cancelable AlertDialog stays showing", blocked.isShowing)
            assertEquals("background BackHandler must not run behind native modal", 0, bgHits)
            blocked.dismiss()
            mainLooper.idle()

            // A cancelable AndroidX ComponentDialog without custom callbacks still dismisses via
            // its OnBackPressedDispatcher fallback (`setContentView` installs ViewTree owner).
            val componentDialog = androidx.activity.ComponentDialog(activity)
            componentDialog.setContentView(android.view.View(activity))
            componentDialog.setCancelable(true)
            componentDialog.show()
            mainLooper.idle()
            val compRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            mainLooper.idle()
            assertEquals(HostedBackResult(HostedBackKind.Handled), compRes)
            assertFalse("cancelable ComponentDialog must dismiss via fallback", componentDialog.isShowing)
            assertEquals("background BackHandler must not run behind ComponentDialog", 0, bgHits)

            // On API < 33, a ComponentDialog's OnKeyListener intercepts KEYCODE_BACK before dismissal.
            var keyBlocked = false
            val keyedDialog = androidx.activity.ComponentDialog(activity)
            keyedDialog.setContentView(android.view.View(activity))
            keyedDialog.setCancelable(true)
            keyedDialog.setOnKeyListener { _, keyCode, _ ->
                if (keyCode == android.view.KeyEvent.KEYCODE_BACK) {
                    keyBlocked = true
                    true
                } else false
            }
            keyedDialog.show()
            mainLooper.idle()
            val keyedRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            mainLooper.idle()
            assertEquals(HostedBackResult(HostedBackKind.Handled), keyedRes)
            org.junit.Assert.assertTrue("OnKeyListener must run on API 31 ComponentDialog", keyBlocked)
            org.junit.Assert.assertTrue("OnKeyListener consuming Back keeps ComponentDialog open", keyedDialog.isShowing)
            keyedDialog.dismiss()
            mainLooper.idle()

            // An OnKeyListener that handles KEYCODE_BACK on ACTION_DOWN only (returning false on
            // ACTION_UP without closing synchronously) still reports Handled rather than Failed.
            var downOnlyHits = 0
            val downOnlyDialog = androidx.activity.ComponentDialog(activity)
            downOnlyDialog.setContentView(android.view.View(activity))
            downOnlyDialog.setCancelable(true)
            downOnlyDialog.setOnKeyListener { _, keyCode, event ->
                if (keyCode == android.view.KeyEvent.KEYCODE_BACK &&
                    event.action == android.view.KeyEvent.ACTION_DOWN
                ) {
                    downOnlyHits++
                    true
                } else false
            }
            downOnlyDialog.show()
            mainLooper.idle()
            val downOnlyRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            mainLooper.idle()
            assertEquals(HostedBackResult(HostedBackKind.Handled), downOnlyRes)
            assertEquals("ACTION_DOWN-only OnKeyListener must run once", 1, downOnlyHits)
            org.junit.Assert.assertTrue("ACTION_DOWN-only listener kept dialog open", downOnlyDialog.isShowing)
            downOnlyDialog.dismiss()
            mainLooper.idle()

            // On API < 33, a focusable Compose Popup handles KEYCODE_BACK and dismisses.
            // Pause Choreographer with a 16 ms frame interval so Popup's LaunchedEffect frame loop
            // advances once per step instead of firing synchronous vsyncs in Robolectric.
            org.robolectric.shadows.ShadowChoreographer.setPaused(true)
            org.robolectric.shadows.ShadowChoreographer.setFrameDelay(Duration.ofMillis(16))
            val showPopup = mutableStateOf(true)
            var popupDismissed = false
            activity.module.view.setContent {
                BasicText("host")
                if (showPopup.value) {
                    androidx.compose.ui.window.Popup(
                        properties = androidx.compose.ui.window.PopupProperties(focusable = true),
                        onDismissRequest = {
                            popupDismissed = true
                            showPopup.value = false
                        },
                    ) {
                        BasicText("popup")
                    }
                }
            }
            repeat(5) {
                mainLooper.idleFor(Duration.ofMillis(16))
            }
            val popupRes = dispatchHostedBack({ it() }, {
                repeat(3) {
                    mainLooper.idleFor(Duration.ofMillis(16))
                }
                true
            }, carried = true, hasOwner = true)
            assertEquals(HostedBackResult(HostedBackKind.Handled), popupRes)
            org.junit.Assert.assertTrue("Compose Popup must dismiss on API 31 agent Back", popupDismissed)
            assertFalse("Compose Popup state clears after dismiss", showPopup.value)

            // When an earlier TYPE_APPLICATION_SUB_PANEL has window focus while a later
            // TYPE_APPLICATION_PANEL does not, agent Back targets the focused window rather than
            // blindly trusting WindowInspector insertion order.
            var subPanelHits = 0
            var panelHits = 0
            val subPanel = object : android.view.View(activity) {
                override fun hasWindowFocus(): Boolean = true
                override fun dispatchKeyEvent(event: android.view.KeyEvent): Boolean {
                    if (event.keyCode == android.view.KeyEvent.KEYCODE_BACK) {
                        if (event.action == android.view.KeyEvent.ACTION_UP) subPanelHits++
                        return true
                    }
                    return super.dispatchKeyEvent(event)
                }
            }
            val panel = object : android.view.View(activity) {
                override fun hasWindowFocus(): Boolean = false
                override fun dispatchKeyEvent(event: android.view.KeyEvent): Boolean {
                    if (event.keyCode == android.view.KeyEvent.KEYCODE_BACK) {
                        if (event.action == android.view.KeyEvent.ACTION_UP) panelHits++
                        return true
                    }
                    return super.dispatchKeyEvent(event)
                }
            }
            val subLp = android.view.WindowManager.LayoutParams(
                android.view.WindowManager.LayoutParams.TYPE_APPLICATION_SUB_PANEL,
            ).apply { token = activity.window.decorView.windowToken }
            val panelLp = android.view.WindowManager.LayoutParams(
                android.view.WindowManager.LayoutParams.TYPE_APPLICATION_PANEL,
            ).apply { token = activity.window.decorView.windowToken }
            activity.windowManager.addView(subPanel, subLp)
            activity.windowManager.addView(panel, panelLp)
            mainLooper.idleFor(Duration.ofMillis(16))
            try {
                val focusRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
                assertEquals(HostedBackResult(HostedBackKind.Handled), focusRes)
                assertEquals("focused TYPE_APPLICATION_SUB_PANEL must receive Back", 1, subPanelHits)
                assertEquals("unfocused later TYPE_APPLICATION_PANEL must not steal Back", 0, panelHits)
            } finally {
                activity.windowManager.removeViewImmediate(panel)
                activity.windowManager.removeViewImmediate(subPanel)
            }
        } finally {
            controller.pause().stop().destroy()
            Shadows.shadowOf(Looper.getMainLooper()).idle()
            org.robolectric.shadows.ShadowChoreographer.reset()
            Exact.live = false
            Exact.reader = null
            Exact.owner = null
        }
    }

    @Test
    @Config(sdk = [35])
    fun api35PredictiveBackRefusesUnclosedFrameworkAlertDialogAndHandlesNoModuleOwners() {
        Exact.owner = null; Exact.reader = null; Exact.live = true; Exact.unshown = false
        HeadlessLaunchTest.Host.backTargets = intArrayOf(1, 1, 1)
        AuthTest.Environment.values.clear()
        val controller = Robolectric.buildActivity(
            ComposeModuleTest.Reader::class.java,
            Intent().putExtra("owner", "0").putExtra("asyncboot", "0").putExtra("splashfade", "1").putExtra("warmlaunch", "0"),
        )
        try {
            controller.create().start().resume().visible()
            val activity = controller.get()
            val mainLooper = Shadows.shadowOf(Looper.getMainLooper())
            // Enable API 33+ predictive back on the test app info, matching app/AndroidManifest.xml.
            ReflectionHelpers.callInstanceMethod<Unit>(
                activity.applicationInfo,
                "setEnableOnBackInvokedCallback",
                ReflectionHelpers.ClassParameter.from(Boolean::class.javaPrimitiveType, true),
            )
            // Under predictive back on API 35 (even before any module view creates moduleOwners),
            // a ComponentDialog with a PRIORITY_OVERLAY callback on OnBackInvokedDispatcher must
            // not have that callback bypassed by directly invoking OnBackPressedDispatcher; agent
            // Back refuses explicitly with Unavailable without dismissing.
            org.junit.Assert.assertNull("no moduleOwners before mounting a hosted view", activity.moduleOwners)
            val comp = androidx.activity.ComponentDialog(activity)
            comp.setContentView(android.view.View(activity))
            comp.setCancelable(true)
            comp.show()
            mainLooper.idle()
            var overlayRan = false
            var keyListenerRan = false
            comp.setOnKeyListener { _, keyCode, _ ->
                if (keyCode == android.view.KeyEvent.KEYCODE_BACK) {
                    keyListenerRan = true
                    comp.dismiss()
                    true
                } else false
            }
            comp.onBackInvokedDispatcher.registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_OVERLAY,
            ) { overlayRan = true }
            val compRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            mainLooper.idle()
            assertEquals(HostedBackKind.Unavailable, compRes.kind)
            org.junit.Assert.assertTrue("ComponentDialog stays open instead of bypassing PRIORITY_OVERLAY", comp.isShowing)
            assertFalse("PRIORITY_OVERLAY callback was not fabricated", overlayRan)
            assertFalse("synthetic KEYCODE_BACK must not reach OnKeyListener on API 35 dialog", keyListenerRan)
            comp.dismiss()
            mainLooper.idle()

            // A ComponentDialog whose window type is set to TYPE_APPLICATION_PANEL still hosts
            // android.R.id.content and predictive Back; agent Back must still refuse before keys.
            val panelDialog = androidx.activity.ComponentDialog(activity)
            panelDialog.window?.setType(android.view.WindowManager.LayoutParams.TYPE_APPLICATION_PANEL)
            panelDialog.setContentView(android.view.View(activity))
            panelDialog.setCancelable(true)
            panelDialog.show()
            mainLooper.idle()
            var panelKeyRan = false
            panelDialog.setOnKeyListener { _, keyCode, _ ->
                if (keyCode == android.view.KeyEvent.KEYCODE_BACK) {
                    panelKeyRan = true
                    panelDialog.dismiss()
                    true
                } else false
            }
            panelDialog.onBackInvokedDispatcher.registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_OVERLAY,
            ) {}
            val panelRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            mainLooper.idle()
            assertEquals(HostedBackKind.Unavailable, panelRes.kind)
            org.junit.Assert.assertTrue("TYPE_APPLICATION_PANEL ComponentDialog stays open", panelDialog.isShowing)
            assertFalse("TYPE_APPLICATION_PANEL ComponentDialog must not receive synthetic KEYCODE_BACK", panelKeyRan)
            panelDialog.dismiss()
            mainLooper.idle()

            // Under predictive back on API 35, a framework AlertDialog ignores KEYCODE_BACK in
            // onKeyUp; agent Back must refuse explicitly instead of reporting Handled while open.
            val alert = android.app.AlertDialog.Builder(activity)
                .setMessage("Framework dialog")
                .setCancelable(true)
                .create()
            alert.show()
            mainLooper.idle()
            val alertRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            mainLooper.idle()
            assertEquals(HostedBackKind.Unavailable, alertRes.kind)
            org.junit.Assert.assertTrue("dialog stays open when predictive back blocks KEYCODE_BACK", alert.isShowing)
            alert.dismiss()
            mainLooper.idle()

            // Under predictive back on API 35, a focusable Compose Popup can register its own
            // PRIORITY_OVERLAY callback via View.findOnBackInvokedDispatcher(); agent Back must
            // refuse explicitly instead of bypassing that callback with synthetic KEYCODE_BACK.
            // Pause Choreographer with a 16 ms frame interval so Popup's LaunchedEffect frame loop
            // advances once per step instead of firing synchronous vsyncs in Robolectric.
            org.robolectric.shadows.ShadowChoreographer.setPaused(true)
            org.robolectric.shadows.ShadowChoreographer.setFrameDelay(Duration.ofMillis(16))
            val requests = ReflectionHelpers.getField<Requests>(activity, "requests")
            requests.perform(intArrayOf(5, 0, 1, 1))
            activity.mount()
            val showPopup = mutableStateOf(true)
            var popupDismissed = false
            var popupOverlayRan = false
            activity.module.view.setContent {
                BasicText("host")
                if (showPopup.value) {
                    androidx.compose.ui.window.Popup(
                        properties = androidx.compose.ui.window.PopupProperties(focusable = true),
                        onDismissRequest = {
                            popupDismissed = true
                            showPopup.value = false
                        },
                    ) {
                        val popupView = androidx.compose.ui.platform.LocalView.current
                        androidx.compose.runtime.DisposableEffect(popupView) {
                            val cb = android.window.OnBackInvokedCallback { popupOverlayRan = true }
                            popupView.findOnBackInvokedDispatcher()?.registerOnBackInvokedCallback(
                                android.window.OnBackInvokedDispatcher.PRIORITY_OVERLAY,
                                cb,
                            )
                            onDispose {
                                popupView.findOnBackInvokedDispatcher()?.unregisterOnBackInvokedCallback(cb)
                            }
                        }
                        BasicText("popup")
                    }
                }
            }
            repeat(5) {
                mainLooper.idleFor(Duration.ofMillis(16))
            }
            val popupRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
            assertEquals(HostedBackKind.Unavailable, popupRes.kind)
            assertFalse("API 35 Popup with PRIORITY_OVERLAY must not be dismissed by synthetic key", popupDismissed)
            assertFalse("PRIORITY_OVERLAY callback was not fabricated", popupOverlayRan)
            org.junit.Assert.assertTrue("Compose Popup stays open on API 35", showPopup.value)

            // Close the Compose Popup, then open an earlier focused hosted TYPE_APPLICATION_SUB_PANEL
            // followed by a later unfocused Exact MENU surface window. Agent Back must still target
            // the focused hosted window and return Unavailable on API 35 instead of falling through
            // to the later Exact surface in WindowInspector insertion order.
            showPopup.value = false
            repeat(3) { mainLooper.idleFor(Duration.ofMillis(16)) }
            val focusedPopup = object : android.view.View(activity) {
                override fun hasWindowFocus(): Boolean = true
            }
            val subLp = android.view.WindowManager.LayoutParams(
                android.view.WindowManager.LayoutParams.TYPE_APPLICATION_SUB_PANEL,
            ).apply { token = activity.window.decorView.windowToken }
            activity.windowManager.addView(focusedPopup, subLp)
            HeadlessLaunchTest.Host.backTargets = intArrayOf(1, 5, 1, 5, 1)
            requests.perform(intArrayOf(5, 0, 1, 1))
            val surfaces = requests.surfaces!!
            surfaces.told(intArrayOf(1, Surfaces.MENU, Surfaces.BACK_DISMISSES, 0, 0, 120, 120, 0, 0, 0), 0)
            mainLooper.idleFor(Duration.ofMillis(16))
            try {
                org.junit.Assert.assertTrue("Exact MENU surface must be open", surfaces.open)
                val windows = android.view.inspector.WindowInspector.getGlobalWindowViews()
                val popupIndex = windows.indexOf(focusedPopup)
                val menuIndex = windows.indexOfLast { activity.ownsSurfaceWindow(it) }
                org.junit.Assert.assertTrue(
                    "Exact MENU surface must be attached after focusedPopup in WindowInspector",
                    popupIndex >= 0 && menuIndex > popupIndex,
                )
                assertFalse("Exact MENU surface must be unfocused", windows[menuIndex].hasWindowFocus())

                val competeRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
                assertEquals(HostedBackKind.Unavailable, competeRes.kind)

                // Removing the focused hosted popup leaves the Exact MENU surface on top, so Back
                // passes through to Exact's surface layer.
                activity.windowManager.removeViewImmediate(focusedPopup)
                mainLooper.idleFor(Duration.ofMillis(16))
                val surfaceRes = dispatchHostedBack({ it() }, { true }, carried = true, hasOwner = true)
                assertEquals(HostedBackKind.PassThrough, surfaceRes.kind)
            } finally {
                surfaces.told(intArrayOf(1, Surfaces.CLOSED, 0, 0, 0, 0, 0, 0, 0, 0), 0)
                if (focusedPopup.isAttachedToWindow) {
                    activity.windowManager.removeViewImmediate(focusedPopup)
                }
            }
        } finally {
            controller.pause().stop().destroy()
            Shadows.shadowOf(Looper.getMainLooper()).idle()
            org.robolectric.shadows.ShadowChoreographer.reset()
            Exact.live = false
            Exact.reader = null
            Exact.owner = null
        }
    }
}
