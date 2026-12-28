//! What the `widgets` of app.json add to an APK (LLP 1126.000 D16).
use crate::build::io;
use crate::Result;
use contract::snapshot::{compile_android, timelines, Declaration, Entry};
use contract::Widget;
use exact_plan::Plan;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// The families that `widget/WidgetText.kt` names.
const FAMILIES: [&str; 3] = ["sans-serif", "serif", "monospace"];
const ANDROID: &str = "xmlns:android=\"http://schemas.android.com/apk/res/android\"";
/// `widget/WidgetText.kt` measures with the same choices.
const LINE: &str = "android:id=\"@+id/exact_widget_view\" android:layout_width=\"wrap_content\" android:layout_height=\"wrap_content\" android:includeFontPadding=\"false\"";

/// The variables of `build.sh` that select a painter, and whether a plan needs it. The app's own
/// library does not change for its widgets, so these select Kotlin sources alone.
type Painter = (&'static str, fn(&Plan) -> bool);
const PAINTERS: [Painter; 5] = [
    ("has_gradients", exact_core_link::plan_uses_gradient),
    (
        "has_background_layers",
        exact_core_link::plan_uses_background_layers,
    ),
    (
        "has_border_patterns",
        exact_core_link::plan_uses_border_patterns,
    ),
    ("has_progress", exact_core_link::plan_uses_android_progress),
    ("has_symbols", exact_core_link::plan_uses_images),
];

/// What [`stage_widgets`] staged, for the scripts of the build.
#[derive(Debug, Default, PartialEq)]
pub struct Staged {
    pub widgets: usize,
    /// Whether one draws a picture.
    pub pictures: bool,
    /// The names in `PAINTERS` that they need.
    pub painters: Vec<&'static str>,
}

/// The part of a kind in the names of its class, its plan and its resources. Android knows a placed
/// widget by its class, so the name does not depend on the order of the entries.
pub(crate) fn slug(kind: &str) -> String {
    kind.bytes().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// The start of the name of each widget's class.
pub(crate) const CLASS: &str = "exact.android.ExactWidget_";

pub(crate) fn class(kind: &str) -> String {
    format!("{CLASS}{}", slug(kind))
}

/// The cells of the smallest family.
fn cells(widget: &Widget) -> (u32, u32) {
    let of = |family: &String| match family.as_str() {
        "systemSmall" => Some((2, 2)),
        "systemMedium" => Some((4, 2)),
        family => family.starts_with("system").then_some((4, 4)),
    };
    let cells = widget.families.iter().filter_map(of).min();
    cells.expect("the check leaves out a widget without a family for the home screen")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

/// A string resource gives a meaning to quotes, backslashes and a leading `@` or `?`.
fn string(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('\'', "\\'");
    let text = text.replace('"', "\\\"");
    let first = if text.starts_with(['@', '?']) {
        "\\"
    } else {
        ""
    };
    format!("{first}{}", escape(&text))
}

/// A Kotlin literal, in which `$` starts a template.
fn literal(text: &str) -> String {
    format!("{text:?}")
        .replace('$', "\\$")
        .replace("\\0", "\\u0000")
}

/// The file that tells Android the sizes of a widget. The size of `n` cells is `70n - 30`:
/// https://developer.android.com/develop/ui/views/appwidgets/layouts
fn provider(widget: &Widget, categories: &str) -> String {
    let (across, down) = cells(widget);
    let (dp, slug) = (|cells: u32| 70 * cells - 30, slug(&widget.kind));
    format!(
        "<appwidget-provider {ANDROID}\n    android:minWidth=\"{0}dp\" android:minHeight=\"{1}dp\" android:targetCellWidth=\"{2}\" android:targetCellHeight=\"{3}\"\n    android:minResizeWidth=\"{0}dp\" android:minResizeHeight=\"{1}dp\" android:resizeMode=\"horizontal|vertical\"\n    android:widgetCategory=\"{categories}\" android:description=\"@string/exact_widget_{slug}_description\"\n    android:initialLayout=\"@layout/exact_widget_{slug}\" android:previewLayout=\"@layout/exact_widget_{slug}\" />\n",
        dp(across),
        dp(down),
        across,
        down,
    )
}

/// The host adds the receiver to the manifest. Before Android 12 a widget has one size and one
/// appearance, so the receiver is off there.
fn receiver(widget: &Widget) -> String {
    let slug = slug(&widget.kind);
    format!(
        "<receiver android:name=\"{}\" android:exported=\"false\" android:enabled=\"@bool/exact_widgets\" android:label=\"@string/exact_widget_{slug}_title\"><intent-filter><action android:name=\"android.appwidget.action.APPWIDGET_UPDATE\" /><action android:name=\"android.intent.action.TIMEZONE_CHANGED\" /><action android:name=\"android.intent.action.TIME_SET\" /></intent-filter><meta-data android:name=\"android.appwidget.provider\" android:resource=\"@xml/exact_widget_{slug}\" /></receiver>\n",
        class(&widget.kind),
    )
}

/// The ground of a widget. The launcher rounds the view with the id `background`:
/// https://developer.android.com/develop/ui/views/appwidgets/enhance
fn ground(inside: &str) -> String {
    format!("<FrameLayout {ANDROID} android:id=\"@android:id/background\" android:layout_width=\"match_parent\" android:layout_height=\"match_parent\" android:theme=\"@android:style/Theme.DeviceDefault.DayNight\" android:background=\"?android:attr/colorBackground\">{inside}</FrameLayout>\n")
}

/// The layouts that every widget draws with. `RemoteViews` cannot set what they fix.
fn layouts() -> Vec<(String, String)> {
    let text = |more: &str| {
        format!("<TextView {ANDROID} {LINE} android:breakStrategy=\"simple\" android:hyphenationFrequency=\"none\" android:ellipsize=\"end\" {more}/>\n")
    };
    let mut all = vec![
        ("".into(), ground("<ImageView android:id=\"@+id/exact_widget_ground\" android:layout_width=\"match_parent\" android:layout_height=\"match_parent\" android:scaleType=\"fitXY\" android:importantForAccessibility=\"no\" /><FrameLayout android:id=\"@+id/exact_widget_content\" android:layoutDirection=\"ltr\" android:layout_width=\"match_parent\" android:layout_height=\"match_parent\" android:layout_margin=\"16dp\" />")),
        ("_box".into(), format!("<FrameLayout {ANDROID} android:id=\"@+id/exact_widget_view\" android:layout_width=\"0dp\" android:layout_height=\"0dp\" />\n")),
        ("_hidden".into(), format!("<FrameLayout {ANDROID} android:id=\"@+id/exact_widget_view\" android:layout_width=\"match_parent\" android:layout_height=\"match_parent\" android:importantForAccessibility=\"noHideDescendants\" />\n")),
        ("_picture".into(), format!("<ImageView {ANDROID} android:id=\"@+id/exact_widget_view\" android:layout_width=\"0dp\" android:layout_height=\"0dp\" android:scaleType=\"fitXY\" />\n")),
        ("_text".into(), text("")),
        ("_heading".into(), text("android:accessibilityHeading=\"true\" ")),
        ("_name".into(), format!("<TextView {ANDROID} android:id=\"@+id/exact_widget_view\" android:layout_width=\"match_parent\" android:layout_height=\"match_parent\" android:gravity=\"center\" android:textAppearance=\"@android:style/TextAppearance.DeviceDefault.Medium\" />\n")),
    ];
    for family in FAMILIES {
        for weight in (100..=900).step_by(100) {
            // A `Chronometer` takes no span, so its layout has the face.
            all.push((
                format!("_clock_{}_{weight}", family.replace('-', "_")),
                format!("<Chronometer {ANDROID} {LINE} android:maxLines=\"1\" android:fontFamily=\"{family}\" android:textFontWeight=\"{weight}\" />\n"),
            ));
        }
    }
    all
}

/// A session opens a plan that names no entry. The file has the entry's name.
fn plan(entry: &Entry) -> Vec<u8> {
    let mut plan = entry.plan.clone();
    plan.snapshot_entry.clear();
    plan.snapshot_refresh = None;
    plan.encode()
}

/// Whether app.json has a widget for a home screen.
pub fn has_widgets(app_dir: &Path) -> Result<bool> {
    let widgets = contract::Manifest::read(app_dir)?.widgets()?;
    Ok(widgets.iter().any(Widget::on_home_screen))
}

/// Writes to `out` what the widgets add: `assets`, `res`, `receivers.xml` and `Declared.kt`. An app
/// without a widget for a home screen gets nothing.
pub fn stage_widgets(app_dir: &Path, app: &Plan, out: &Path) -> Result<Staged> {
    let manifest = contract::Manifest::read(app_dir)?;
    let refused = |errors: Vec<_>| contract::format_compile_errors(&errors);
    let entries = compile_android(app_dir, &manifest).map_err(refused)?;
    if entries.is_empty() {
        return Ok(Staged::default());
    }
    let saved = timelines(&entries, app).map_err(refused)?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut strings = String::new();
    let mut receivers = String::new();
    let mut rows = String::new();
    let mut classes = String::new();
    let mut pictures = false;
    for (kind, entry) in &entries {
        let Declaration::Widget(widget) = &entry.declaration else {
            continue;
        };
        let slug = slug(kind);
        let title = widget.title.clone().unwrap_or_else(|| widget.words());
        let description = widget.description.clone().unwrap_or_else(|| widget.words());
        for (part, text) in [("title", &title), ("description", &description)] {
            let _ = writeln!(
                strings,
                "<string name=\"exact_widget_{slug}_{part}\">{}</string>",
                string(text)
            );
        }
        // From API 36 a widget can ask to stay off the lock screen, where it would show to anyone.
        for (dir, categories) in [
            ("xml", "home_screen"),
            ("xml-v36", "home_screen|not_keyguard"),
        ] {
            let file = format!("res/{dir}/exact_widget_{slug}.xml");
            files.push((file, provider(widget, categories).into()));
        }
        // The launcher shows this until the first update, and in its list of widgets.
        let first = ground(&format!("<TextView android:layout_width=\"match_parent\" android:layout_height=\"match_parent\" android:padding=\"16dp\" android:gravity=\"center\" android:text=\"@string/exact_widget_{slug}_title\" android:textAppearance=\"@android:style/TextAppearance.DeviceDefault.Medium\" />"));
        files.push((format!("res/layout/exact_widget_{slug}.xml"), first.into()));
        files.push((format!("assets/widgets/{slug}.plan"), plan(entry)));
        receivers += &receiver(widget);
        let names = saved.iter().find(|row| row.kind == *kind).map(|row| {
            let resources = row.resources.iter().map(|name| format!("\0{name}"));
            literal(&format!("{}{}", row.value, resources.collect::<String>()))
        });
        let names = names.unwrap_or_else(|| "null".into());
        let (class, kind) = (class(kind), literal(kind));
        let _ = writeln!(rows, "    Triple(\"{class}\", {kind}, {names}),");
        let _ = writeln!(
            classes,
            "class ExactWidget_{slug} : ExactWidget({kind}, \"{slug}\")"
        );
        pictures |= exact_core_link::plan_uses_images(&entry.plan);
    }
    let kotlin = format!("package exact.android\n\n/** The class of each widget, its kind, and the value that the app saves for it with the resources that the value reads. */\ninternal val declaredWidgets = listOf<Triple<String, String, String?>>(\n{rows})\n\n{classes}");
    let mut styles = String::new();
    for family in FAMILIES {
        for weight in (100..=900).step_by(100) {
            let _ = writeln!(styles, "<style name=\"exact_widget_{}_{weight}\"><item name=\"android:fontFamily\">{family}</item><item name=\"android:textFontWeight\">{weight}</item></style>", family.replace('-', "_"));
        }
    }
    let values = |body: &str| format!("<resources>\n{body}</resources>\n").into_bytes();
    let on = |value: bool| values(&format!("<bool name=\"exact_widgets\">{value}</bool>\n"));
    files.extend([
        (
            "res/values/exact_widgets.xml".into(),
            values(&format!("{strings}{styles}")),
        ),
        ("res/values/exact_widgets_on.xml".into(), on(false)),
        ("res/values-v31/exact_widgets_on.xml".into(), on(true)),
        ("receivers.xml".into(), receivers.into_bytes()),
        ("Declared.kt".into(), kotlin.into_bytes()),
    ]);
    files.extend(layouts().into_iter().map(|(name, xml)| {
        (
            format!("res/layout/exact_widget{name}.xml"),
            xml.into_bytes(),
        )
    }));
    for (name, bytes) in files {
        let file = out.join(name);
        io(
            fs::create_dir_all(file.parent().unwrap()),
            "stage the widgets",
        )?;
        io(fs::write(file, bytes), "stage the widgets")?;
    }
    let needed = |(_, uses): &&Painter| entries.values().any(|entry| uses(&entry.plan));
    Ok(Staged {
        widgets: entries.len(),
        pictures,
        painters: PAINTERS
            .iter()
            .filter(needed)
            .map(|(name, _)| *name)
            .collect(),
    })
}

#[cfg(test)]
#[path = "widgets_tests.rs"]
mod tests;
