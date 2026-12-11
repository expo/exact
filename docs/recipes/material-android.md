# Recipe: Android Material 3 and Expressive

Write standard Contract tags and ARIA roles first. Exact renders Material 3 automatically: `header` top bars, root `role="tablist"` nav bars, filled/tonal/outlined/text/icon/segmented buttons, checkboxes, radios, switches, indeterminate `progress`, filled fields, menus, Compose date/time pickers, alerts, bottom sheets, pull-to-refresh, grouped lists, and predictive back.

Omit colours and fonts for Material You (Android 12+) and the device's system font. A concrete `AccentColor` in `app.forma` seeds the 36-role tonal-spot palette.

## Compose Material 3 islands

For widgets without HTML/ARIA equivalents (chips, cards, search bars, FABs, rails, drawers, carousels), host a `ComposeView` in `modules/android/*.kt`:

```json
{ "modules": [{ "tag": "m3-card", "hosts": ["android"] }] }
```

```kotlin
package exact.app

import android.content.Context
import android.content.res.Resources.NotFoundException
import android.os.Build
import android.view.View
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.*
import androidx.compose.ui.platform.ComposeView
import dev.exact.canvas.NativeModule
import org.json.JSONObject

object M3Card : NativeModule {
    override fun create(context: Context, props: JSONObject): View = ComposeView(context).apply {
        setContent {
            val dark = isSystemInDarkTheme()
            val base = if (dark) darkColorScheme() else lightColorScheme()
            val scheme = if (Build.VERSION.SDK_INT >= 31) try {
                if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
            } catch (_: NotFoundException) { base } else base
            MaterialTheme(colorScheme = scheme) { Surface { Text("Material 3") } }
        }
    }
    override fun update(view: View, props: JSONObject) {}
    override fun destroy(view: View) { (view as ComposeView).disposeComposition() }
}
```

Register `override val modules = mapOf("m3-card" to M3Card)` in `class exact.app.Modules : NativeModules`. In Contract, guard `m3-card` with `if page.platform == "android"` (`page` from `exactPage()`).

- **Auto-link & Expressive:** `androidx.compose` / `@Composable` links Material 3 1.4.0 (`libs.versions.toml`). Expressive (`MaterialExpressiveTheme`, `LoadingIndicator`, wavy progress) awaits 1.5+ and an RFC (LLP 1115.001.001).
- **Sizing, drag & back:** call `events.wrapContent()` in `sizing`; return `NativeModule.DRAG_HORIZONTAL` in `dragAxes`; pin `androidx.activity:activity-compose:1.8.2` in `host.android.maven` for `BackHandler`.
- **Tokens & pickers:** `ExactForma(view)` reads `.color`/`.length`/`.number`; declare a hatch in `app.json`, set `hatch=` on date/time `input`, and override `ExactHatches.picker` ([hatches](../../host/android/HOSTED-VIEWS.md#pickers-and-hatches-llp-1115001000)).
- **Refs:** [Matrix](../contract-for-agents.md#material-3-and-expressive-on-android) · [Maven](../../host/android/PACKAGING.md#maven-libraries-one-locked-verified-gradle-graph-llp-1133008-d8-item-5).
