# Wrapped line height on Android

The test reads label and textarea frames from the scene after JNI measurement.
It checks the baseline intervals and the last line against Android’s layouts
with Poppins Regular and the system sans face. Each density has line heights
that round in both directions. The tight case checks the final descent.
The frame must cover the full layout. When drawing the label, only the
first row below it may have antialiasing under half coverage.

Run from the repository root on an arm64 emulator. Set `POPPINS` to the
regular TTF with a line gap of 100 units per 1,000. Set `ANDROID_HOME`,
`KOTLIN_HOME` and `CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER` to the SDK,
Kotlin distribution and NDK’s `aarch64-linux-android29-clang`. Put JDK 17
or newer, Kotlin 2, Android build tools and platform tools on `PATH`.

```sh
set -eu
out=$(mktemp -d)
probe=android/hybrid/tests/line_height
host=android/hybrid/app/src/main/java/exact/android
sdk=$ANDROID_HOME/platforms/android-36/android.jar
mkdir -p "$out/assets/app_assets" "$out/lib/arm64-v8a"
cp "$POPPINS" "$out/assets/app_assets/Poppins-Regular.ttf"
echo '{"stacks":{"8":["Poppins"]}}' > "$out/assets/font-stacks.json"
cargo run --profile host-dev -p contract --bin contract -- build "$probe/app.contract" -o "$out/assets/height.plan"
RUSTFLAGS="--cfg exact_native --cfg exact_scene_admission --cfg exact_android_canvas --cfg exact_field_sizing --cfg exact_typography" \
    cargo build -p exact-android --target aarch64-linux-android --profile host-dev
cp target/aarch64-linux-android/host-dev/libexact_android.so "$out/lib/arm64-v8a/"
set --
for file in "$host"/*.kt; do
    case "$file" in
        */Tier2Shaper.kt|*/GrowingFieldStub.kt|*/ExactFontRegistryStub.kt) continue ;;
    esac
    set -- "$@" "$file"
done
kotlinc -jvm-target 17 -classpath "$sdk" -d "$out/test.jar" "$@" \
    "$host/fields/GrowingField.kt" "$host/fonts/ExactFontRegistry.kt" \
    "$host/dialogs/SheetDetentState.kt" "$probe/LineHeightTest.kt"
d8 --lib "$sdk" --min-api 29 --output "$out" "$out/test.jar" "$KOTLIN_HOME/lib/kotlin-stdlib.jar"
aapt2 link -I "$sdk" --manifest "$probe/AndroidManifest.xml" -A "$out/assets" -o "$out/test.apk"
(cd "$out" && zip -q test.apk classes.dex lib/arm64-v8a/libexact_android.so)
keytool -genkeypair -alias test -keyalg RSA -keystore "$out/keys" -storepass testonly -dname CN=Test
apksigner sign --ks "$out/keys" --ks-pass pass:testonly --out "$out/signed.apk" "$out/test.apk"
adb install -t "$out/signed.apk"
trap 'adb uninstall org.exact.lineheight' EXIT
adb shell am instrument -w org.exact.lineheight/exact.android.LineHeightTest | tee "$out/result"
grep -q 'result=passed' "$out/result"
```
