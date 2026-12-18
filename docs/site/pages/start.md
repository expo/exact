# Run your first Exact app

This guide installs the `exact` command, creates an app from the [Hello example](https://github.com/expo/exact/tree/main/apps/hello) and runs it on each platform your computer can build for. It ends with the loop you repeat while you work: edit, check, test and verify.

If you already use Exact 2, keep that checkout and [start in a separate directory](migrate.md).

## Install Exact

Exact builds from source. Install [Git](https://git-scm.com), [rustup](https://rustup.rs/) and the version of [Bun](https://bun.com/) in [package.json](https://github.com/expo/exact/blob/main/package.json). Then clone the repository and install the `exact` command.

```sh
git clone https://github.com/expo/exact.git
cd exact
bun install --frozen-lockfile
cargo install --locked --path cli
exact setup
```

The first `cargo` command makes `rustup` fetch the Rust version that [rust-toolchain.toml](https://github.com/expo/exact/blob/main/rust-toolchain.toml) pins. The install takes several minutes and puts `exact` in Cargo's `bin` directory, which `rustup` adds to your `PATH`. Keep the clone: `exact` builds apps from its sources. To update, run `git pull` in the clone and repeat the `bun install` and `cargo install` commands.

`exact setup` reports which platforms this computer can build for. On a Mac with Xcode and the Android SDK, it prints:

```text
setup (aarch64-apple-darwin)
  web ready (local-no-platform-sdk)
  ios ready (local-xcode)
  macos ready (local-xcode)
  linux unavailable — Linux alpha builds require a Linux x86-64 machine with GTK 4
  android ready (local-android-sdk)
```

Some guides run commands from the clone with `target/debug/exact` instead of the installed command. `cargo build --locked -p exact-cli --bin exact` builds that copy.

## Install platform tools

The web needs nothing more. Each other platform needs its own tools, which its guide lists.

| Platform | Build on | Tools |
| --- | --- | --- |
| [Web](../../@main/web/AUTHORING.md) | Any computer | Nothing more |
| [iOS](platforms/ios.md) | A Mac with Apple silicon | Xcode and the Rust target `aarch64-apple-ios-sim` |
| [macOS](platforms/macos.md) | A Mac with Apple silicon | Xcode |
| [Android](platforms/android.md) | A Mac or Linux computer | JDK 17 or later, the Android SDK and NDK, Kotlin and the Rust target `aarch64-linux-android` |
| [Linux](platforms/linux.md) | Linux x86-64 | GTK 4.14 development files, and the Linux presenters from the clone |
| [Windows](platforms/windows.md) | Windows x64 | The Visual Studio C++ build tools, and `contract` and `exact-windows` from the clone |
| [Terminal](platforms/terminal.md) | A Mac or Linux computer | `exact-tui-build` and `exact-tui-stub` from the clone |

Add the Rust targets for iOS and Android from the clone, so that they match its pinned Rust version:

```sh
rustup target add aarch64-apple-ios-sim aarch64-linux-android
```

### TypeScript tools

An app with an `app.ts` needs TypeScript tools on macOS, Android and Linux, and on the web or in `exact test` when `app.ts` imports a `local/*` or companion module: pinned builds of esbuild and the TypeScript compiler, and for Android the `exact-ts-build` program from the clone. Terminal apps and a standalone single-file `app.ts` on the web or in `exact test` need none. Install them once from the clone, with `platform` set to `darwin-arm64` on a Mac or `linux-x64` on Linux:

```sh
platform=darwin-arm64
tools="${XDG_CACHE_HOME:-$HOME/.cache}/exact/ts-tools"
root="$tools/esbuild-0.28.2-tsc-7.0.2"
mkdir -p "$root"
echo '{}' > "$root/package.json"
bun add --cwd "$root" --exact "@esbuild/$platform@0.28.2" "@typescript/typescript-$platform@7.0.2"
cp -R "$root/node_modules/@esbuild/$platform/bin" "$root/bin"
cp -R "$root/node_modules/@typescript/typescript-$platform/lib" "$root/lib"
cargo install --locked --path js/ts-build --root "$tools"
```

`exact` finds the tools in that directory, so they do not need to be on your `PATH`, whatever Cargo's warning says. Run the `cargo install` line again after you update the clone. Without them, building such an app, or checking it with `exact check macos` or `exact check linux`, stops with `contract-ts-tools-missing`.

## Create an app

Copy Hello's two files out of the clone into a new directory.

```sh
mkdir ../my-app
cp apps/hello/app.json apps/hello/app.contract ../my-app
cd ../my-app
```

In `app.json`, replace `Hello` with your app's name and `com.exact.hello` with an identifier you own, such as `com.example.myapp`. `app.id` is the app's identity on every platform. An app directory can hold these files:

| File | Contents |
| --- | --- |
| `app.json` | The app's name and identity, and settings for each platform under `host`. Required. |
| `app.contract` | The app's views, state, routes and actions, written in [Contract](contract.md). Required. |
| `app.ts` | [TypeScript functions](typescript.md) that the app's resources call. |
| `app.forma` | Design tokens: named colors and lengths that styles read. |
| `app.test.contract` | Tests that `exact test` runs. |
| `terminal.contract` | The [terminal](platforms/terminal.md) app's view, with sizes in character cells. |

## Run the app

Run `exact dev` in the app's directory. It builds the app, serves the web build at a local address such as `http://127.0.0.1:8765` and rebuilds after each saved change. Open the address to see **Hello world**. While it runs, press a key to open the app on another platform.

| Key | Action |
| --- | --- |
| `w` | Open the web build in your browser. |
| `i` | Build the app and open it in the iOS Simulator. |
| `I` | Pick an iOS Simulator, then open the app in it. |
| `m` | Build and open the native macOS app. |
| `r` | Rebuild now. |
| `l` | Show or hide the iOS Simulator's logs. |
| `?` | List the keys. |
| `q` | Quit. |

To start on one platform, name it: `exact dev web` opens the browser, `exact dev ios` the iOS Simulator and `exact dev macos` the macOS app, and `exact dev linux` opens a native window on Linux. Android, Windows and the terminal have their own commands in their guides.

## Edit, check and test

Give the greeting a test ID in `app.contract` so a test can find it.

```contract
component Hello:
  view:
    text "Hello world" testId="greeting"
```

Then add `app.test.contract` beside it.

```contract
test "Hello greets the world":
  expect text "greeting" == "Hello world"
```

Run these commands in the app's directory after each change. None of them needs a device, a simulator or a platform SDK.

```sh
exact check
exact check ios
exact fmt
exact test
exact verify
```

- `exact check` reports syntax and type errors in `app.contract` and its imports, each with an ID that `exact explain` describes. Name a platform, such as `exact check android`, to also check that the platform can show everything the app uses.
- `exact fmt` formats `app.contract`. Pass a file name to format another file, or `--check` to report without writing.
- `exact test` runs each test in `app.test.contract` in a fresh session and prints `1 tests, 0 failed`. Change the greeting and run it again to see the failure.
- `exact verify` explores the app's states and checks for runtime errors, unreachable routes, controls without names, URLs that do not reopen the same state and requests answered out of order.

## Build for a platform

`exact dev` runs development builds. To produce something to share or install, build for one platform.

| Platform | Command | Output |
| --- | --- | --- |
| Web | `exact --static-web build . --out dist` | A static site in `dist`, ready to [serve and deploy](../../@main/web/AUTHORING.md#serve-and-deploy) |
| iOS | `exact build ios --sdk simulator --host-pack ../ios-host-simulator` | An app bundle in `.exact/build/ios/simulator/`, after you [build the iOS host](platforms/ios.md#build-the-app) |
| macOS | `exact build macos` | An app bundle in `.exact/build/macos/` |
| Android | `exact build android --profile app-drop` | `.exact/build/android/app.apk`, to install with `adb install -r` |
| Linux | `exact build linux` | An executable in `target/exact-linux/build/`, and a Debian package with `--release` |
| Windows | `contract build app.contract --target windows -o app.plan` | A plan that `exact-windows` opens |
| Terminal | `exact tui build terminal.contract app.ts -o my-app` | One executable |

The [iOS](platforms/ios.md), [Android](platforms/android.md), [macOS](platforms/macos.md) and [Linux](platforms/linux.md) guides cover release builds.

The [command reference](../../@main/cli/REFERENCE.md) lists every command and flag. Run `exact help build`, or `exact help` with any other command, for the same details in the terminal.

## Next steps

- [Learn Contract: a guide for humans](contract.md)
- [Build a website](../../@main/web/AUTHORING.md)
- [Choose a platform](platforms/index.md)
- [Explore the Notes app](../../@main/apps/notes/README.md)
