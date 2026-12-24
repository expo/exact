# Signed updates for an app with `delivery.json` (LLP 1030.006). `build.sh` sources this file.
# An app without one takes none of these steps, and its APK holds nothing of them (P9).

has_delivery=0
if [ -f "$app_dir/delivery.json" ]; then
    if [ "$use_core" = 1 ]; then
        has_delivery=1
    else
        echo "warning: This APK leaves out delivery.json and cannot receive signed updates, because it was not built with --core. See toolchain/guides/app.md." >&2
    fi
fi

# Checks the signed root, refuses by name what an update cannot serve yet, and writes the
# bootstrap with the digests of the embedded plan and bytecode.
delivery_assets() {
    [ "$has_delivery" = 1 ] || return 0
    host_tool exact-android-tool stage-delivery "$app_dir" "$stage/assets" \
        "cleartext=$allow_cleartext" "open-url=$has_open_url" "world=$world_game" \
        "launch-requests=$(ls "$stage/assets/launch.exls" 2>/dev/null)"
}

# The library is the same for every app: it holds no part of a plan.
delivery_library() {
    [ "$has_delivery" = 1 ] || return 0
    if [ "$installed" = 1 ]; then
        echo "This toolchain has no Android library for delivery.json. Build from a source checkout." >&2
        exit 1
    fi
    echo "[2c/6] Building libexact_delivery.so for delivery.json..."
    printf '{\n  global:\n    Java_exact_android_DeliveryNative_*;\n  local:\n    *;\n};\n' > "$stage/delivery.map"
    delivery_map="$root/target/android/delivery.map"
    cmp -s "$stage/delivery.map" "$delivery_map" || cp "$stage/delivery.map" "$delivery_map"
    set --
    delivery_flags="-C link-arg=-Wl,--gc-sections -C link-arg=-Wl,--icf=all -C link-arg=-Wl,--pack-dyn-relocs=android+relr -C link-arg=-Wl,--use-android-relr-tags -C link-arg=-Wl,--exclude-libs,ALL -C link-arg=-Wl,-z,max-page-size=16384"
    if [ "$profile" = web ] && [ -n "$sysroot" ] && [ -d "$sysroot/lib/rustlib/src/rust/library/std" ]; then
        set -- -Z build-std=std,panic_abort
        delivery_flags="$delivery_flags -Zunstable-options -C panic=immediate-abort"
        export RUSTC_BOOTSTRAP=1
    fi
    (
        export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang" \
            CC_aarch64_linux_android="$clang" \
            AR_aarch64_linux_android="$ar_bin" \
            RUSTFLAGS="$delivery_flags"
        run_locked_cdylib_build "$android_lock" "$stage/unstripped/libexact_delivery.so" "" "$delivery_map" \
            cargo build --manifest-path "$root/Cargo.toml" --profile "$profile" \
            --config "profile.${profile}.strip=false" -p exact-android-delivery \
            --target aarch64-linux-android --message-format=json-render-diagnostics "$@"
    )
    unset RUSTC_BOOTSTRAP
    "$strip_bin" --strip-all -o "$stage/lib/arm64-v8a/libexact_delivery.so" "$stage/unstripped/libexact_delivery.so"
}

# The application class owns the release that every window of the process runs.
delivery_manifest() {
    [ "$has_delivery" = 1 ] || return 0
    sed 's/"exact\.android\.ExactApplication"/"exact.android.ExactDeliveryApplication"/' \
        "$stage/AndroidManifest.xml" > "$stage/delivery-manifest.xml"
    mv "$stage/delivery-manifest.xml" "$stage/AndroidManifest.xml"
}
