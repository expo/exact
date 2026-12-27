# The home screen widgets of an app whose app.json has `widgets` (LLP 1126.000 D16). `build.sh`
# sources this file before the resources of Android libraries, which it adds the widgets' to.
# An app without one takes none of these steps, and its APK holds nothing of them (P9).

has_widgets=0 widget_pictures=0
# Only an entry with a `system` family has a place on a home screen.
if grep -q '"widgets"' "$app_dir/app.json" && grep -q '"system[SMLE][A-Za-z]*"' "$app_dir/app.json"; then
    # The stage refuses what a widget cannot draw, so a build that leaves them out does without it.
    if [ "$installed$export_kit" != 0 ]; then
        no_widgets="this toolchain has no widget library. Build it from a source checkout"
    elif [ "$has_delivery" = 1 ]; then
        no_widgets="a signed update cannot replace their plans yet"
    else
        no_widgets=""
        widget_facts=$(host_tool exact-android-tool stage-widgets "$app_dir" "$stage/assets/app.plan" "$nv_stage/widgets")
        eval "$widget_facts"
    fi
    if [ -n "$no_widgets" ]; then
        echo "warning: This APK leaves out the \`widgets\` of app.json: $no_widgets." >&2
    fi
fi
if [ "$has_widgets" = 1 ]; then
    cp -R "$nv_stage/widgets/assets/widgets" "$stage/assets/"
    export EXACT_ANDROID_WIDGETS="$nv_stage/widgets/res"
fi

widget_library() {
    [ "$has_widgets" = 1 ] || return 0
    echo "[2f/6] Building libexact_widget.so for the widgets of app.json..." >&3
    host_library widget WidgetNative "--cfg exact_native --cfg exact_typography --cfg exact_canvas_images -C force-unwind-tables=no -C link-arg=-Wl,--no-eh-frame-hdr"
}

widget_resources() {
    [ "$has_widgets" = 1 ] || return 0
    # With libraries, their archive has these resources too.
    [ -f "$nv_stage/src/resources.zip" ] ||
        "$build_tools/aapt2" compile --dir "$EXACT_ANDROID_WIDGETS" -o "$stage/widgets.zip"
    python3 -I - "$stage/AndroidManifest.xml" "$nv_stage/widgets/receivers.xml" <<'PYEOF'
from pathlib import Path
import sys
manifest, receivers = map(Path, sys.argv[1:])
end = "</application>"
manifest.write_text(manifest.read_text().replace(end, receivers.read_text() + end))
PYEOF
}
