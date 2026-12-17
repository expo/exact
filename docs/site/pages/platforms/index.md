# Choose a platform

One app directory runs on the web, iOS, macOS, Android, Linux, Windows and the terminal. Start on the web: `exact dev` serves an app on any computer. Each guide lists the tools a platform needs, how to run the app while you work and how to build it.

| Platform | Build on | Run while you work | Status |
| --- | --- | --- | --- |
| [Web](../../../@main/web/AUTHORING.md) | Any computer | `exact dev web` | Most mature |
| [iOS](ios.md) | A Mac with Apple silicon and Xcode | `exact dev ios` | Most mature |
| [macOS](macos.md) | A Mac with Apple silicon and Xcode | `exact dev macos` | Most mature, in active bring-up |
| [Android](android.md) | A Mac or Linux computer with the Android SDK | Rebuild and reinstall | Ready to try |
| [Windows](windows.md) | Windows x64 with the Visual Studio C++ build tools | `exact-windows app.plan` | Ready to try, as a preview |
| [Terminal](terminal.md) | A Mac or Linux computer | `exact tui dev` | Ready to try |
| [Linux](linux.md) | Linux x86-64 with GTK 4 | `exact dev linux` | Alpha |

`exact setup` reports which of the web, iOS, macOS, Linux and Android this computer can build for. It does not check Windows or the terminal.

## Check a platform without its tools

`exact check` takes a platform name and reports what that platform cannot show, without its SDK or a device. Run it for each platform you plan to ship before you install that platform's tools.

```sh
exact check web
exact check ios
exact check macos
exact check android
exact check linux
```

Windows and the terminal have no `exact check` host. `exact-windows` checks a plan before it opens a window, and `exact tui build` refuses styles a terminal cannot draw.

## Not in the beta

The beta release targets the web, iOS and Android, and work on macOS, Windows and Linux continues in stages beside it. These are out of scope until after the beta:

- **watchOS and tvOS.** No `exact` command accepts them. Two trial apps, a watchOS counter and a tvOS scorekeeper, run on the shared runtime. Other work for these platforms waits.
- **Direct3D 12.** Games draw with Metal, Vulkan and WebGPU on the web. The Windows preview draws with Exact's CPU painter.
- **More Android controls.** The [Android guide](android.md#what-android-shows) lists what Android shows today. The rest are decided by measurement on phones.
- **A Windows package.** `exact build windows` refuses: no Windows packager exists yet. Run a compiled plan with `exact-windows`.

The [beta scope](https://github.com/expo/exact/blob/main/rules/DEFERRED.md) lists every deferral.
