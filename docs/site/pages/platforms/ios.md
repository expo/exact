# Develop and build for iOS

Exact builds a native UIKit app for iPhone and iPad. `exact dev ios` runs it in the iOS Simulator while you edit, and `exact build ios` writes an app bundle.

## Install the tools

On a Mac with Apple silicon, follow [Install Exact](../start.md#install-exact), then install Xcode with an iOS Simulator runtime. Add the Rust target for the Simulator from the clone, so that it matches the pinned Rust version:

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

The development host cannot do everything a built app can. `exact dev ios` stops with `dev.refused` when the app:

- Reads an HTTP data source: `The interactive iOS simulator host cannot send requests for HTTP source`.
- Has an `app.ts`: the message says that the app's sources `need a data carrier`.
- Has its own Swift files: `prebuilt iOS development host cannot load app-owned Swift`.

[Build the app](#build-the-app) to run an app with an HTTP data source in the Simulator.

## App settings

`app.json` sets the app's identity and its iOS settings.

| Key | Sets | Default |
| --- | --- | --- |
| `app.id` | The bundle identifier | Required |
| `short_name`, then `name` | The name under the icon | The app's name |
| `app.version` | The version | `1.0.0` |
| `host.ios.buildNumber`, then `app.buildNumber` | The build number | `1` |
| `host.ios.minimumOS` | The oldest iOS the app supports | `17.0` |
| `host.ios.deviceFamily` | `iphone`, `ipad` or both | |

The build writes the app's privacy manifest from the grants in `app.json`. It refuses raw `host.ios.infoPlist` and `host.ios.entitlements` dictionaries: an app asks for access through grants and [packages](../../../@main/modules/AUTHORING.md#ask-for-access) instead.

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

The build writes the app bundle to `.exact/build/ios/simulator/`, named after the app without spaces. Replace `MyApp` and `com.example.myapp` with your app's name and `app.id`.

The prebuilt host cannot take an app with an `app.ts` or its own Swift files: `exact build ios` stops with `build.stamp-refused` and names what it cannot stamp.

To package the app for phones, the App Store or EAS Submit, follow [Export a mobile package](../../../@main/toolchain/guides/store.md#prepare-on-a-mac).
