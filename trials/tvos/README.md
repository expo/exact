# Focus and Select on tvOS

This trial (LLP 1172.015 E13) runs one scorekeeper. It uses the Contract compiler, Apple session, generated scene records and Apple snapshot. UIKit owns directional focus, native button actions and the root Menu gesture. The session runs off the main thread and receives the acknowledgement after the display transaction completes.

The experiment covers one fixed viewport, single-line text and system buttons. It leaves device distribution, accessibility qualification, resizing, navigation and general app admission open. It adds no target to the beta CLI.

## Compile the scorekeeper

From the repository root on an Apple silicon Mac, use the pinned Rust toolchain, Xcode and Python 3. In one shell, compile the score plan. Keep the same shell for the following commands.

```sh
set -eu
export CARGO_TARGET_DIR="$PWD/target"
trial=trials/tvos
mkdir -p target
scene_dir() {
  python3 -c '
import json, sys
rows = map(json.loads, sys.stdin)
out, = [r["out_dir"] for r in rows if r["reason"] == "build-script-executed"
        and "#exact-scene@" in r["package_id"]]
print(out)' < target/score-build.jsonl
}
cargo build --locked -p contract --bin contract
target/debug/contract build "$trial/app.contract" --target tvos -o target/score.plan
```

## Replay the session on the Mac

```sh
cargo rustc --locked -p exact-apple-session --lib --crate-type staticlib \
  --message-format=json-render-diagnostics > target/score-build.jsonl
scene=$(scene_dir)
mkdir -p target/score-mac
cp "$scene/Scene-native.h" target/score-mac/Scene.h
cat "$scene/Scene-native.swift" apple/swift/SnapAreas.swift > target/score-mac/Scene.swift
swiftc -parse-as-library -I target/score-mac -import-objc-header apple/include/Session.h \
  target/score-mac/Scene.swift apple/scene/SceneReads.swift apple/swift/Snapshot.swift "$trial/Remote.swift" \
  "$trial/tests/Play.swift" target/debug/libexact_apple_session.a -o target/play-score
target/play-score target/score.plan
```

## Put the score over ChronoBounce

Use an Apple silicon Mac with the Xcode Metal toolchain, XcodeGen and a tvOS simulator runtime. Boot an Apple TV simulator at 1080p and set `TV` to its identifier. Run the compile steps above first to define `scene_dir` and produce the score plan.

The game uses the same Metal view and scene lifecycle as iOS. The scorekeeper owns its score. Its buttons update Contract state independently of the game. This example has no motion or haptic output and does not package a device app.

```sh
triple=aarch64-apple-tvos-sim
rustup target add "$triple"
RUSTFLAGS="--cfg exact_apple_world" cargo rustc --locked -p exact-apple-session --lib --crate-type staticlib --target "$triple" \
  --message-format=json-render-diagnostics > target/score-build.jsonl
cargo run --locked -p exact-apple-tool --example tvos
scene=$(scene_dir)
cp "$scene/Scene.h" "$scene/Scene.swift" target/score.plan "$trial/project.yml" target/tvos/
xcodegen generate --spec target/tvos/project.yml
xcodebuild -project target/tvos/Score.xcodeproj -scheme Score -destination "id=$TV" \
  -derivedDataPath target/tvos/build build
xcrun simctl install "$TV" target/tvos/build/Build/Products/Debug-appletvsimulator/Score.app
xcrun simctl launch "$TV" org.exact.trial.score
```

To run the UI test, repeat the `xcodebuild` command with `test` in place of the final `build`. The test reads the drawable size and frame counter from the mounted view. It presses Right and Select, checks the score, leaves with Menu and returns to the same game.

## Launch just the scorekeeper on a simulator

Install a tvOS runtime in Xcode. Boot an Apple TV simulator and set `TV` to its identifier from `xcrun simctl list devices booted`. Continue in the same shell.

```sh
triple=aarch64-apple-tvos-sim
rustup target add "$triple"
cargo rustc --locked -p exact-apple-session --lib --crate-type staticlib --target "$triple" \
  --message-format=json-render-diagnostics > target/score-build.jsonl
scene=$(scene_dir)
app=target/Score.app
mkdir -p "$app"
cp "$trial/Info.plist" target/score.plan "$app/"
sdk=$(xcrun --sdk appletvsimulator --show-sdk-path)
xcrun --sdk appletvsimulator swiftc -parse-as-library \
  -target arm64-apple-tvos18.0-simulator -sdk "$sdk" -I "$scene" \
  -import-objc-header apple/include/Session.h "$scene/Scene.swift" \
  apple/scene/SceneReads.swift apple/swift/Snapshot.swift "$trial/Remote.swift" "$trial/Television.swift" \
  "target/$triple/debug/libexact_apple_session.a" -framework Security \
  -Xlinker -dead_strip -o "$app/Score"
codesign --force --sign - "$app"
xcrun simctl install "$TV" "$app"
xcrun simctl launch "$TV" org.exact.trial.score
```

Start at Home. Press Down and confirm disabled Reset is skipped. Press Right and Select twice. Away stays focused as the score reaches 0–2. Press Down and Select. The score returns to 0–0 and focus leaves Reset. Menu exits to the system.
