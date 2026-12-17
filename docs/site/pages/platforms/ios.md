# Develop and build for iOS

Exact builds a native UIKit app for iPhone and iPad. `exact dev ios` runs it in the iOS Simulator while you edit, and `exact build ios` writes an app bundle.

## Install the tools

On a Mac with Apple silicon, follow [Install Exact](../start.md#install-exact), then install Xcode with an iOS Simulator runtime. Add the Rust target for the Simulator (and `aarch64-apple-ios` if you pack a device host) from the clone, so that it matches the pinned Rust version:

```sh
rustup target add aarch64-apple-ios-sim
```

`exact setup` reports `ios ready` once it finds Xcode.

## Run the app in the Simulator

```sh
exact dev ios
```

The first run compiles the Simulator host, which takes several minutes. Later runs reuse it. `exact dev ios` then boots a Simulator, installs the app and opens it, and relaunches it after each saved change. It also serves the web build at a local address, as `exact dev` does.

While it runs, press `I` to pick another Simulator, `l` to show the app's logs, `w` to open the web build and `q` to quit. The Simulator you pick is saved in `.exact/simulator` in the app's directory.

The development host cannot do everything a built app can. `exact dev ios` stops with `dev.refused` for features the interactive Simulator host does not link, such as:

- An HTTP data source: `The interactive iOS simulator host cannot send requests for HTTP source`.
- An `app.ts`: the message says that the app's sources `need a data carrier`, or that interactive iOS mode does not yet host app-source carriers.
- App-owned Swift files: `prebuilt iOS development host cannot load app-owned Swift`.
- Gestures, `wakelock`, `scroll-start="end"`, collections or declared game worlds.

To run an app with an HTTP data source in the Simulator, build a standalone Simulator app from the clone:

```sh
cargo run --locked -p exact-apple-tool -- build simulator --app ../my-app/app.contract development
```

## App settings

`app.json` sets the app's identity and its iOS settings.

| Key | Sets | Default |
| --- | --- | --- |
| `app.id` | The bundle identifier | Required |
| `short_name`, then `name` | The name under the icon | The app's name |
| `app.version` | The version | `1.0.0` |
| `host.ios.buildNumber`, then `app.buildNumber` | The build number | `1` |
| `host.ios.minimumOS` | The oldest iOS the app supports | `17.0` |
| `host.ios.deviceFamily` | Array of `iphone`, `ipad` or both (for example `["iphone"]`) | `["iphone", "ipad"]` |

The build derives the app's privacy manifest (`PrivacyInfo.xcprivacy`) from the compiled Contract plan and host APIs. It refuses raw `host.ios.infoPlist` and `host.ios.entitlements` dictionaries: an app asks for access through grants and [packages](../../../@main/modules/AUTHORING.md#ask-for-access) instead.

## Build the app

`exact build ios` stamps the app onto a prebuilt iOS host. When you install Exact from a clone, build that host from the clone and pass it with `--host-pack`. The host matches the clone's commit, so build it again after you update the clone. In the clone, build the Simulator host beside your app's directory:

```sh
cargo run --locked --release -p exact-apple-tool -- pack-dev-sim ../ios-host-simulator
```

Building the host takes several minutes. Then, in the app's directory, stamp the app onto it, which takes less than a second, and install it in a running Simulator:

```sh
exact build ios --sdk simulator --host-pack ../ios-host-simulator
xcrun simctl install booted .exact/build/ios/simulator/MyApp.app
xcrun simctl launch booted com.example.myapp
```

The build writes the app bundle to `.exact/build/ios/simulator/`, named after the app without spaces. Replace `MyApp` and `com.example.myapp` with your app's name and `app.id`. The prebuilt Simulator host shares `exact dev ios`'s no-network-transport binary; for HTTP data sources in the Simulator, build a standalone app with `exact-apple-tool build simulator` above.

To build a device preview archive (`.ipa`) on a Mac with Xcode, pack the device host from the clone and run `exact build ios --profile app-drop`:

```sh
cargo run --locked --release -p exact-apple-tool -- pack-dev-device ../ios-host-device
exact build ios --profile app-drop --host-pack ../ios-host-device
```

This writes the stamped device bundle and `<AppName>.ipa` to `.exact/build/ios/device/`. `--profile app-drop` targets devices (`--sdk device`, the default) and is refused with `--sdk simulator`. Run `exact build ios --profile app-drop --plan --json` to check preview support and inspect blockers without building.

The prebuilt host cannot take every app: features such as an `app.ts`, custom Swift files, collections, canvas worlds, gestures, `wakelock`, `copyText` or `delivery.json` require a native build. When stamping is refused, `exact build ios` stops with `build.stamp-refused` and names the blockers; run `exact build ios --plan --json` to inspect them in advance.

## Foldable layouts

For foldable and dual-screen layouts, read `devicePosture`, `horizontalViewportSegments` and `verticalViewportSegments` from `exactViewport()` and size panes with `env(viewport-segment-* x y)` lengths. The [Duo Lab example](https://github.com/expo/exact/tree/main/apps/duo-lab) exercises side-by-side and stacked pane arrangements on iOS, Android and the web.

To package the app for phones, the App Store or EAS Submit, follow [Export a mobile package](../../../@main/toolchain/guides/store.md#prepare-on-a-mac).
