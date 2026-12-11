package dev.exact.canvas

import android.content.res.Configuration
import android.graphics.Paint
import android.view.View
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.util.ReflectionHelpers

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], manifest = Config.NONE)
class RefreshThemeTest {
    @Test fun discRefreshesPaletteColoursOnNightModeConfigurationChange() {
        val context = RuntimeEnvironment.getApplication()
        val lightConfig = Configuration(context.resources.configuration).apply {
            uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or Configuration.UI_MODE_NIGHT_NO
        }
        @Suppress("DEPRECATION")
        context.resources.updateConfiguration(lightConfig, context.resources.displayMetrics)

        val refresh = Refresh(context)
        val disc = ReflectionHelpers.getField<View>(refresh, "disc")
        val ground = ReflectionHelpers.getField<Paint>(disc, "ground")
        val stroke = ReflectionHelpers.getField<Paint>(disc, "stroke")
        val roles = Palette.read(context)
        val lightGround = roles[8] // SURFACE_CONTAINER_HIGH
        val lightInk = roles[5] // ON_SURFACE_VARIANT
        assertEquals(lightGround, ground.color)
        assertEquals(lightInk, stroke.color)

        val darkConfig = Configuration(lightConfig).apply {
            uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or Configuration.UI_MODE_NIGHT_YES
        }
        @Suppress("DEPRECATION")
        context.resources.updateConfiguration(darkConfig, context.resources.displayMetrics)
        disc.dispatchConfigurationChanged(darkConfig)

        val darkGround = roles[Palette.ROLES + 8]
        val darkInk = roles[Palette.ROLES + 5]
        assertNotEquals(lightGround, darkGround)
        assertEquals(darkGround, ground.color)
        assertEquals(darkInk, stroke.color)
    }
}
