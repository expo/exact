# Phone Check (LLP 1279 Step 5a)

Small release app exercising the compiled app-code capabilities that require a physical iPhone or Android device:

1. **Timers & Random** — measures 20× 5 ms `exact_app::sleep` lateness (p50/p95 in µs), `interval`, `timeout`, `now_ms`, and `random_bytes`.
2. **App Life & Finish Task** — subscribes to `exact_app::life()` (background and return the app to see `Background` / `Foreground` events logged) and calls `life::begin_background_task` (prints ~30 s remaining on iOS; prints the Android 12+ WorkManager refusal on Android).
3. **Keychain / Keystore (80 KiB)** — writes, times reading, verifies, and deletes an 80 KiB secret (larger than `app.ts`'s 64 KiB cap) under `WhenUnlockedThisDeviceOnly`.
4. **Face / Biometric Unlock Prompt** — writes and reads a `UserPresence` secret displaying custom prompt words (`"Confirm your identity to read the Exact phone-check secret"`) in Face ID / Touch ID / BiometricPrompt.
5. **Secure Enclave / StrongBox Keys** — creates two hardware-backed P-256 keys, reports `hardware_backed` and `strong_box`, signs a challenge, performs ECDH `agree` between both keys, and deletes them.
6. **Files, Assets, Blocking & Watch** — inspects `files::dirs()`, reads bundled `assets/probe.txt`, performs native `std::fs` I/O on `exact_app::blocking(...)`, and verifies `files::watch(...)` delivers an OS change event.
7. **Background Tasks** — reports `background::availability()`, registers refresh (`bgRefresh`) and processing (`bgProcess`) tasks, schedules a refresh request, and prints any headless wake timestamps recorded in `files::private`.

## Build and install

From the repository root:

```sh
# iPhone (unsigned release — sign with your team profile before installing on device)
exact build ios --release --unsigned app-library/phone-check

# Android (release APK)
exact build android --release app-library/phone-check
```

## Triggering a background wake on device

- **iOS (LLDB attached while backgrounded):**
  ```lldb
  e -l objc -- (void)[[BGTaskScheduler sharedScheduler] _simulateLaunchForTaskWithIdentifier:@"dev.exact.phonecheck.exact.bg.refresh"]
  ```
- **Android (ADB):**
  ```sh
  adb shell cmd jobscheduler run -f dev.exact.phonecheck <job-id>
  ```
  Reopen the app and tap **7. Register & Inspect Background Tasks** to confirm the headless wake timestamp appears in `wakes=[...]`.
