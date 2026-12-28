package exact.android

import android.content.Context
import java.util.Locale

@Suppress("UNUSED_PARAMETER", "NOTHING_TO_INLINE")
internal inline fun formatTag(context: Context?, locale: Locale): String = ExactWallClock.normalizeLanguageTag(locale)
