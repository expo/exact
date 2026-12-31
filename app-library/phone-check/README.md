# Phone Check (LLP 1279 Step 5a)

Small release app (`dev.exact.appcode`) exercising the compiled app-code capabilities on iPhone and Android.

On startup, it runs every probe that needs no person and asks for no permission (`timers`, `life`, `secret`, `enclave`, `files`, `background`), prints one line per probe to stderr (`PHONE <probe> OK: <values>` or `PHONE <probe> WRONG: <values>`), and shows the same lines on screen. Buttons below also run each probe individually, including the interactive biometric unlock and document picker probes:

1. **Timers & Random** — measures 20× 5 ms `exact_app::sleep` lateness (p50/p95 in µs), `interval`, `timeout`, `now_ms`, and `random_bytes`.
2. **App Life & Finish Task** — subscribes to `exact_app::life()` (background and return the app to see `Background` / `Foreground` events logged) and calls `life::begin_background_task` (prints ~30 s remaining on iOS; prints the Android 12+ JobScheduler refusal on Android).
3. **Keychain / Keystore (80 KiB)** — writes, times reading, verifies, and deletes an 80 KiB secret (larger than `app.ts`'s 64 KiB cap) under `WhenUnlockedThisDeviceOnly`.
4. **Face / Biometric Unlock Prompt** — writes and reads a `UserPresence` secret displaying custom prompt words (`"Confirm your identity to read the Exact phone-check secret"`) in Face ID / Touch ID / BiometricPrompt.
5. **Secure Enclave / StrongBox Keys** — creates two hardware-backed P-256 keys, reports `hardware_backed` and `strong_box`, signs a challenge, performs ECDH `agree` between both keys, and deletes them.
6. **Files, Assets, Blocking & Watch** — inspects `files::dirs()`, reads bundled `assets/probe.txt`, performs native `std::fs` I/O on `exact_app::blocking(...)`, and verifies `files::watch(...)` delivers an OS change event.
7. **Background Tasks** — reports `background::availability()`, registers refresh (`bgRefresh`) and processing (`bgProcess`) tasks, schedules a refresh request, and prints any headless wake timestamps recorded in `files::private`.
8. **Document Picker** — opens the system document picker (`UIDocumentPickerViewController` on iOS, Storage Access Framework `ACTION_OPEN_DOCUMENT` on Android), activates the returned bookmark/URI lease via `files::open_picked`, reads its contents through standard Rust file I/O (or detached POSIX fd on Android), and releases the lease.

## Run the daily checks locally

Run these commands from the repository root on an Apple silicon Mac. Each test
creates its own device and deletes it after the run. The iOS test uses Xcode
and an installed iOS simulator runtime.

```sh
cargo test -p exact-apple-tool --test phone_check_simulator -- --ignored --nocapture
```

For Android, install the Android Emulator and an arm64 system image for
Android 36.1 with Google Play or Android 36 with Google APIs. The test builds
a release APK with the local CLI.

```sh
cargo build -p exact-cli --bin exact --target-dir target
cargo test -p exact-android --test phone_check_emulator -- --ignored --nocapture
```

The separate macOS benchmark measures timer lateness and secret reads.
Running it writes to the login keychain. To compile it without running it, use
`cargo build -p exact-library-session --example bench_services --features timers,secrets`.

## Build and install

From the repository root:

```sh
# iPhone (unsigned arm64 release — sign with your team profile before installing on device)
exact-apple-tool build device core --app app-library/phone-check/app.contract

# Android (release APK signed with the debug/test key)
(cd app-library/phone-check && exact build android --release)
```

## Triggering a background wake on device

- **iOS (LLDB attached while backgrounded):**
  ```lldb
  e -l objc -- (void)[[BGTaskScheduler sharedScheduler] _simulateLaunchForTaskWithIdentifier:@"dev.exact.appcode.refresh"]
  ```
- **Android (ADB):**
  ```sh
  adb shell cmd jobscheduler run -f dev.exact.appcode <job-id>
  ```
  Reopen the app and tap **7. Register & Inspect Background Tasks** to confirm the headless wake timestamp appears in `wakes=[...]`.
