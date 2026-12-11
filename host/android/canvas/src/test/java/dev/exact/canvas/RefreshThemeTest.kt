package dev.exact.canvas

import android.content.Intent
import android.content.res.Configuration
import android.graphics.Paint
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.util.ReflectionHelpers

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], manifest = Config.NONE, shadows = [HeadlessLaunchTest.Host::class, AuthTest.Environment::class])
class RefreshThemeTest {
    class Reader : ExactActivity() {
        override fun getDisplay(): android.view.Display =
            getSystemService(android.hardware.display.DisplayManager::class.java).getDisplay(0)
    }

    @Test fun spinningOverlayDiscUpdatesOnNightModeAndPaletteChangesThroughActivityConfigure() {
        Exact.owner = null; Exact.reader = null; Exact.live = true; Exact.unshown = false
        val controller = Robolectric.buildActivity(
            Reader::class.java,
            Intent().putExtra("owner", "0").putExtra("asyncboot", "0").putExtra("splashfade", "1").putExtra("warmlaunch", "0"),
        )
        try {
            controller.create().start().resume().visible()
            val activity = controller.get()
            val root = activity.findViewById<FrameLayout>(android.R.id.content).getChildAt(0) as ViewGroup

            val lightConfig = Configuration(activity.resources.configuration).apply {
                uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or Configuration.UI_MODE_NIGHT_NO
            }
            @Suppress("DEPRECATION")
            activity.resources.updateConfiguration(lightConfig, activity.resources.displayMetrics)
            activity.onConfigurationChanged(lightConfig)

            // Mount Refresh inside parent.overlay as Scrolling.attach does; Android does not dispatch
            // View.onConfigurationChanged to overlay views, so ExactActivity.configure() must push updates.
            val refresh = Refresh(activity)
            val scroller = Scrolling.Scroller(1).also { it.pull = refresh; it.overlay = root.overlay }
            root.overlay.add(refresh)
            val scrollers = ReflectionHelpers.getField<HashMap<Int, Scrolling.Scroller>>(activity.view.scrolling, "scrollers")
            scrollers[1] = scroller
            refresh.pull(200f)
            refresh.refreshing()
            assertTrue(refresh.spinning)

            val disc = ReflectionHelpers.getField<View>(refresh, "disc")
            val ground = ReflectionHelpers.getField<Paint>(disc, "ground")
            val stroke = ReflectionHelpers.getField<Paint>(disc, "stroke")
            val fill = ReflectionHelpers.getField<Paint>(disc, "fill")
            val roles = Palette.read(activity)
            val lightGround = roles[Refresh.SURFACE_CONTAINER_HIGH]
            val lightInk = roles[Refresh.ON_SURFACE_VARIANT]
            assertEquals(lightGround, ground.color)
            assertEquals(lightInk, stroke.color)
            assertEquals(lightInk, fill.color)

            // Night-mode toggle while spinning (roles array unchanged, night flips false -> true).
            val darkConfig = Configuration(lightConfig).apply {
                uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or Configuration.UI_MODE_NIGHT_YES
            }
            @Suppress("DEPRECATION")
            activity.resources.updateConfiguration(darkConfig, activity.resources.displayMetrics)
            activity.onConfigurationChanged(darkConfig)

            val darkGround = roles[Palette.ROLES + Refresh.SURFACE_CONTAINER_HIGH]
            val darkInk = roles[Palette.ROLES + Refresh.ON_SURFACE_VARIANT]
            assertNotEquals(lightGround, darkGround)
            assertTrue(refresh.spinning)
            assertEquals(darkGround, ground.color)
            assertEquals(darkInk, stroke.color)
            assertEquals(darkInk, fill.color)

            // Contrast / wallpaper palette change without a night-mode flip (ContrastChangeListener calls configure()).
            ground.color = 0x11223344
            stroke.color = 0x11223344
            fill.color = 0x11223344
            ReflectionHelpers.setField(activity, "toldColors", IntArray(Palette.ROLES * 2))
            ReflectionHelpers.callInstanceMethod<Unit>(activity, "configure")
            assertTrue(refresh.spinning)
            assertEquals(darkGround, ground.color)
            assertEquals(darkInk, stroke.color)
            assertEquals(darkInk, fill.color)
        } finally {
            controller.pause().stop().destroy()
            Exact.live = false
            Exact.reader = null
            Exact.owner = null
        }
    }
}
