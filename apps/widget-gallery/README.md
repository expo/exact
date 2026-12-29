# Widget Gallery

Run the gallery on macOS 14 or later. From this directory, check the declarations, run the sample navigation test and build the app.

```sh
exact check macos --strict
exact test app.test.contract --target macos
exact build macos --release
open .exact/build/macos/WidgetGallery.app
```

**Previous** and **Next** step through 30 samples in the app. The same Contract components draw 14 medium and 10 small widgets. Change a widget's family, preview or refresh function in [app.json](app.json). The host supplies the content size in [app.contract](app.contract). WidgetKit supplies it on the desktop.

[app.ts](app.ts) returns entries five minutes apart. WidgetKit schedules their display independently of the gallery controls. The readings, locations and times are simulated. Phone, message and playback symbols illustrate status and have no actions.

The local build lets you inspect the gallery in its own window. To install desktop widgets, sign the app and its embedded extension with your team identity.
