# Android platform controls

The Material controls in `android/hybrid/app/src/material/controls` replace
`ExactControlsStub.kt` in a host that selects them. This Gradle project compiles
them with the canvas host and runs their tests on APIs 29, 36 and 37. It needs
JDK 21, Gradle 9.6 or newer and the Android 36 SDK in `ANDROID_HOME`. Run from
the repository root:

```sh
gradle -p android/hybrid/tests/material \
    --project-cache-dir "$PWD/target/android/gradle" testDebugUnitTest
```

The hourly unit `android-hybrid-jvm` runs the same command.

After a change to how a field ends a composition, or to how the activity follows the system's dark mode,
also run the command with `-PplainHost`. It links the stubs of `maxlength` and of the schemes, as an app
without them does. That code also ends compositions and shows a new mode, so only this build shows whether
the host does so without it. No scheduled unit runs it.

`MinContentTest` and `LanguageTest` measure text here too, because they need Android's own line
breaker and fonts.
`DocumentsTest` runs the installed `documents` module here, because it needs Android's own document contract
and URI grants.
`WindowEdgesTest` runs here on API 29 because the window's own decor decides which insets reach the page.

`build.sh` always uses the stub. A host that selects the controls also needs
these inputs:

- the `material-tabs` feature of `exact-android`, which marks the projected
  navigation bar. Without it, every tab list stays drawn;
- Material Components, with the version in `build.gradle`;
- `android:supportsRtl="true"` in the manifest to show tabs from right to left
  and switches that are on at the left. Without it, both stay drawn.
