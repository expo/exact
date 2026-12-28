# Reads what `stage-native-views` reported about the app and its installed modules into the
# variables of `build.sh`, which sources this file.

provider_flag() {
    value=$(sed -n "s/^$1=//p" "$stage/providers.meta")
    case "$value" in
        0|1) echo "$value" ;;
        *) echo "Update exact-android-tool to report $1 as 0 or 1." >&2; exit 1 ;;
    esac
}
has_inputs=$(provider_flag single_line_inputs)
has_keyboard=$(provider_flag keyboard)
has_image_data=$(provider_flag image_data)
for name in child_order material_backdrop text_root tap_positions gestures bound_shapes \
    bound_dashes bound_outlines vector_loops field_length viewport_scheme shared_streams
do
    eval "$name=\$(provider_flag $name)"
done
api_level=$(sed -n 's/^min_sdk=//p' "$stage/providers.meta")
: "${api_level:?Update exact-android-tool to report the app minimum API}"
# The file of each row is there when the modules of the app have that part.
for row in \
    has_open_url:url/OpenUrlGrants.kt \
    has_share_pictures:SharedPngs.kt \
    has_canvas_capture:capture/CaptureGrants.kt \
    has_live_updates:activities/Declared.kt \
    has_local_calls:calls.kt \
    has_launch:launch.kt \
    has_clipboard_html:WriteHtml.kt \
    has_clipboard_png:WritePng.kt \
    has_audio_level:PlaybackLevel.kt \
    has_native_views:nv_entry.kt
do
    if [ -f "$nv_stage/src/${row#*:}" ]; then eval "${row%%:*}=1"; else eval "${row%%:*}=0"; fi
done
