# The canonical renderer's library (LLP 1172.023.007), for an app that names it in app.json. The
# engine's library gives it the scene's rows, so both are built with the same options.
if [ -n "$drawn" ] || [ "$has_collection$has_frames$has_native_views$has_video" != 0000 ]; then
    echo "The canonical renderer draws no Android app with a canvas, a collection, a video, a web page or a native view yet. Remove \`renderer\` from app.json." >&2
    exit 1
fi
echo "[2a/6] Building libexact_canonical.so..." >&3
require_ndk
if [ -z "${EXACT_SPIRV_VAL:-}" ] && command -v bun >/dev/null 2>&1; then
    eval "$(bun "$root/gpu/scripts/vulkan-environment.mjs")"
fi
canonical_cfgs=$(printf '%s\n' "$rustflags" | grep -o -e '--cfg [^ ]*' | tr '\n' ' ')
(
    export CARGO_TARGET_DIR="$root/target/android/canonical-target" \
        CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang" \
        CC_aarch64_linux_android="$clang" AR_aarch64_linux_android="$ar_bin" \
        EXACT_VULKAN_MANIFEST_SHA256="$(cat "$root/canonical/checks/tests/vulkan.sha256")" \
        RUSTFLAGS="$canonical_cfgs-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,defs"
    run_locked_cdylib_build "$root/target/android/canonical-target.lock" \
        "$stage/unstripped/libexact_canonical.so" "" "" \
        cargo build --locked --offline --manifest-path "$root/canonical/android/Cargo.toml" --release \
        --target aarch64-linux-android --message-format=json-render-diagnostics \
        --config 'profile.release.panic="abort"' --config 'profile.release.lto="fat"' \
        --config 'profile.release.codegen-units=1'
)
strip_library canonical
