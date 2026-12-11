package dev.exact.app

import android.content.Context
import android.content.ContextWrapper
import android.content.res.ColorStateList
import android.content.res.Resources
import android.content.res.TypedArray
import android.os.Build
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.annotation.RealObject
import org.robolectric.shadow.api.Shadow
import org.robolectric.util.ReflectionHelpers
import org.robolectric.util.ReflectionHelpers.ClassParameter

@RunWith(RobolectricTestRunner::class)
@Config(
    minSdk = 35,
    maxSdk = 36,
    shadows = [MaterialTest.AvailableColorStateList::class, MaterialTest.DynamicTypedArray::class],
)
class MaterialTest {
    private val context: Context get() = RuntimeEnvironment.getApplication()
    private val accent = 0xFFD97706.toInt()

    @Test fun missingDynamicColoursUseTheBaseline() {
        for (api in listOf(31, 33, Build.VERSION.SDK_INT)) {
            withSdk(api) {
                val missing = MissingColours(context)
                for (dark in listOf(false, true)) {
                    val expected = baseline(dark)
                    assertEquals(expected.toString(), pickerColorScheme(missing, dark, null).toString())
                    val accented = pickerColorScheme(missing, dark, accent)
                    assertEquals(expected.surface, accented.surface)
                    assertEquals(expected.secondary, accented.secondary)
                    assertEquals(expected.error, accented.error)
                    assertEquals(accentRoles(dark), primaryRoles(accented))
                }
                assertTrue("dynamic colours were attempted on API $api", missing.reads > 0)
            }
        }
    }

    @Test fun availableDynamicColoursAreKept() {
        for (api in listOf(31, 33, Build.VERSION.SDK_INT)) {
            withSdk(api) {
                for (dark in listOf(false, true)) {
                    val expected = if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
                    assertEquals(expected.toString(), pickerColorScheme(context, dark, null).toString())
                    val accented = pickerColorScheme(context, dark, accent)
                    assertEquals(expected.surface, accented.surface)
                    assertEquals(expected.secondary, accented.secondary)
                    assertEquals(expected.error, accented.error)
                    assertEquals(accentRoles(dark), primaryRoles(accented))
                }
            }
        }
    }

    @Test fun zeroedOrPartialDynamicTypedArrayUsesTheBaseline() {
        for (api in listOf(31, Build.VERSION.SDK_INT)) {
            withSdk(api) {
                for (dark in listOf(false, true)) {
                    val expected = baseline(dark)
                    val available = if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)

                    // Every TypedArray lookup returns 0 while Resources.getColor still succeeds.
                    DynamicTypedArray.dropAll = true
                    try {
                        assertEquals(expected.toString(), pickerColorScheme(context, dark, null).toString())
                    } finally {
                        DynamicTypedArray.dropAll = false
                    }

                    // Roles matching onSurface's ARGB return 0 while primary and surface remain visible.
                    DynamicTypedArray.dropArgb = available.onSurface.toArgb()
                    try {
                        assertEquals(expected.toString(), pickerColorScheme(context, dark, null).toString())
                    } finally {
                        DynamicTypedArray.dropArgb = null
                    }

                    // The probe resource resolves to a transparent placeholder without throwing.
                    val transparent = TransparentProbe(context)
                    assertEquals(expected.toString(), pickerColorScheme(transparent, dark, null).toString())

                    // On API 31-33, a missing neutral-variant seed must not slip through setLuminance.
                    if (api < 34) {
                        val noNeutralVariant = TransparentProbe(context, onlyId = android.R.color.system_neutral2_600)
                        assertEquals(expected.toString(), pickerColorScheme(noNeutralVariant, dark, null).toString())
                    }
                }
            }
        }
    }

    // Simulate the older API surface on the same runtime as the dynamic-colour oracle. Refuse its colour reads
    // and API 31's tone method; this does not establish that the dialogs render on Android 10/11.
    @Test fun android10And11UseTheBaselineAndKeepTheAuthoredAccent() {
        val missing = MissingColours(context)
        for (oldSdk in listOf(29, 30)) {
            withSdk(oldSdk) {
                for (dark in listOf(false, true)) {
                    val expected = baseline(dark)
                    assertEquals(expected.toString(), pickerColorScheme(missing, dark, null).toString())
                    val accented = pickerColorScheme(missing, dark, accent)
                    assertEquals(expected.surface, accented.surface)
                    assertEquals(expected.secondary, accented.secondary)
                    assertEquals(expected.error, accented.error)
                    assertEquals(accentRoles(dark), primaryRoles(accented))
                }
            }
        }
        assertEquals("older releases never read dynamic colours", 0, missing.reads)
    }

    private inline fun withSdk(api: Int, block: () -> Unit) {
        val prev = Build.VERSION.SDK_INT
        ReflectionHelpers.setStaticField(Build.VERSION::class.java, "SDK_INT", api)
        try {
            block()
        } finally {
            ReflectionHelpers.setStaticField(Build.VERSION::class.java, "SDK_INT", prev)
        }
    }

    private fun baseline(dark: Boolean) = if (dark) darkColorScheme() else lightColorScheme()

    private fun primaryRoles(s: ColorScheme) = listOf(
        s.primary, s.onPrimary, s.primaryContainer, s.onPrimaryContainer, s.inversePrimary, s.surfaceTint,
    )

    private fun accentRoles(dark: Boolean): List<Color> {
        // #D97706 at Material's primary-role tones, verified against Android 12's CAM16 conversion.
        // Newer framework withLStar implementations use a different solver from AndroidX Core 1.16.
        val colors = if (dark) {
            listOf(0xFFFFB77A, 0xFF4E2600, 0xFF6F3900, 0xFFFFDCC1, 0xFF914C00, 0xFFFFB77A)
        } else {
            listOf(0xFF914C00, 0xFFFFFFFF, 0xFFFFDCC1, 0xFF2F1500, 0xFFFFB77A, 0xFF914C00)
        }
        return colors.map { Color(it) }
    }

    /** Fails the Resources.getColor probe; Material 1.5's TypedArray read is exercised by [DynamicTypedArray]. */
    private class MissingColours(context: Context) : ContextWrapper(context) {
        var reads = 0
        @Suppress("DEPRECATION")
        private val missing = object : Resources(context.assets, context.resources.displayMetrics, context.resources.configuration) {
            override fun getColor(id: Int, theme: Theme?): Int {
                reads++
                throw NotFoundException("No dynamic colour for $id")
            }
        }
        override fun getResources() = missing
    }

    /** Returns a transparent placeholder from Resources.getColor without throwing NotFoundException. */
    private class TransparentProbe(context: Context, private val onlyId: Int? = null) : ContextWrapper(context) {
        @Suppress("DEPRECATION")
        private val transparent = object : Resources(context.assets, context.resources.displayMetrics, context.resources.configuration) {
            override fun getColor(id: Int, theme: Theme?): Int =
                if (onlyId == null || id == onlyId) 0x00FFFFFF else context.resources.getColor(id, theme)
        }
        override fun getResources() = transparent
    }

    @Implements(TypedArray::class)
    class DynamicTypedArray {
        @RealObject private lateinit var array: TypedArray

        @Implementation fun getColor(index: Int, defValue: Int): Int {
            if (dropAll) return defValue
            val value: Int = Shadow.directlyOn(
                array,
                TypedArray::class.java,
                "getColor",
                ClassParameter.from(Int::class.javaPrimitiveType, index),
                ClassParameter.from(Int::class.javaPrimitiveType, defValue),
            )
            return if (dropArgb != null && value == dropArgb) defValue else value
        }

        companion object {
            var dropAll = false
            var dropArgb: Int? = null
        }
    }

    @Implements(ColorStateList::class)
    class AvailableColorStateList {
        @RealObject private lateinit var colors: ColorStateList

        @Implementation fun withLStar(tone: Float): ColorStateList {
            if (Build.VERSION.SDK_INT < 31) throw NoSuchMethodError("ColorStateList.withLStar requires API 31")
            return Shadow.directlyOn(colors, ColorStateList::class.java, "withLStar", ClassParameter.from(Float::class.javaPrimitiveType, tone))
        }
    }
}
