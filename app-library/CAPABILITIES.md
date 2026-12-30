<!-- Generated from app-library/tables/capabilities.toml (P15). Edit the table, never this file. -->

# App code capabilities

What app code beside `app.contract` can do across languages and hosts. TypeScript (`app.ts`) sets the floor for compiled code and never its limit: native compiled code can do what the host permits, and places where ordinary `app.ts` lacks a capability are recorded as gaps.

## Capabilities

| Capability | What it does | Grant | Limits |
| --- | --- | --- | --- |
| Answer a resource | Answer a declared Contract resource from app code. | `none` | **4,096 records per turn:** Exact copies and checks a whole batch before starting any work; SDKs split larger bursts with EXACT_AGAIN. **16 MiB per turn:** Exact copies and checks one batch of records and views before starting any work; larger data travels as a handle or in parts. |
| Answer an action | Answer a Contract mutation sent by an action from app code. | `none` | **4,096 records per turn:** Exact copies and checks a whole batch before starting any work; SDKs split larger bursts with EXACT_AGAIN. **16 MiB per turn:** Exact copies and checks one batch of records and views before starting any work; larger data travels as a handle or in parts. |
| Several calls waiting | Keep one or more calls waiting for replies without delaying other calls of the same app. | `none` | **One turn thread per library:** App state is single-threaded so turns never race; calls interleave at await points. |
| Send HTTP | Send HTTP requests from a resource or action through Exact under declared net.fetch grants. | `net.fetch <origin>` | **Concurrent requests:** On native hosts no limit of Exact's own; up to 100 connections per host to an HTTP/1.1 server on Apple and older Android (API 29–30), and the browser's connection pool on the web. **16 MiB per reply on the web:** On native hosts replies have no limit of Exact's own (bounded only by memory); web replies stay capped at 16 MiB until step 5 streams replies in parts. Request bodies travel inside one 16 MiB turn batch until step 5. **No redirects on the web:** Browsers follow redirects before page code can check the destination against net.fetch grants. **No net.fetch local-network on the web:** A web page cannot resolve addresses to identify hosts on the local network. |
| Direct functions | Call a synchronous compiled function from app.ts over typed records and tables without a turn. | `none` | **At most 8 parameters:** Direct C trampolines pass a fixed stack array of DirectArg slots. **No session state or host I/O:** Direct functions run on the caller's thread without a turn so they cannot re-enter TypeScript or hold a session. |
| Tables | Read flat-record Contract lists in place through IBSL v1 table views and keep handles across awaits. | `none` | **At most 64 columns per row:** IBSL v1 encodes column nullability in a 64-bit mask per row. **256 MiB kept per session:** Temporary per-session cap on kept handles until step 3 replaces it with platform memory. **16 MiB per flat-record list argument:** Temporary cap on one-pass plan-to-table encoding until step 3 moves tables outside turn batches. |
| Timers, clock, and random | Await sleep, intervals, and timeouts following the host or test clock, read now and Instant, and draw system random bytes. | `none` | **Native timer precision:** Native hosts schedule timers directly on OS kernel timers (kqueue NOTE_CRITICAL on Apple, timerfd on Linux/Android) with no shared slow tick; browsers clamp nested web timers to at least 4 ms. **Deterministic test clock:** Under exact test, timers, now, Instant, and random bytes follow the test clock and advance only with clock +N. |
| App life | Receive foreground, background, and memory-warning events, and ask the OS for brief background finish time where supported. | `none` | **Background execution window:** iOS grants roughly 30 s via UIApplication.beginBackgroundTask and delivers TaskExpiring shortly before termination; macOS uses ProcessInfo.beginActivity without a 30 s cutoff; Android 12+ has no silent equivalent (use WorkManager or a foreground service); web delivers visibilitychange/pagehide and refuses begin_background_task. |
| Secrets and hardware keys | Read, write, and delete secrets under secret.keep grants with full store accessibility, unlock prompts, access groups, and hardware-backed keys. | `secret.keep <key>` | **Native secret size:** Native stores accept arbitrary sizes up to the 16 MiB turn batch limit (no 64 KiB cap like app.ts). **Hardware key backing:** Apple uses Secure Enclave (P-256 ECDSA, ECIES, ECDH); Android uses Keystore with StrongBox where present and TEE fallback (P-256 ECDSA and ECDH on API 31+); Windows TPM keys are a dated gap. **No web secret store:** Browsers have no hardware-backed system secret store, so secrets are refused on the web. |
| App folders, picked files, assets, and watch | Discover app folders, open user-picked files across launches, read bundled assets, run blocking I/O off the turn thread, watch paths for changes, and use OPFS private storage on the web. | `none` | **Standard language file I/O:** Compiled native code reads and writes directly with std::fs, fopen, FileManager, or java.io.File inside the returned app folders and opened picked handles. **Web uses OPFS:** Web provides files::private backed by the Origin Private File System and files::asset over bundled files; native folders, picked handles, and OS watchers are refused on the web. **Isolated test folder:** exact test assigns each test a fresh temporary directory that persists across reload and is deleted when the test finishes. |
| Background work | Schedule refresh and long processing tasks that open the library without a screen and run one declared source. | `background.sync` | **System scheduling:** iOS (BGTaskScheduler) and Android (WorkManager, 15-minute minimum recurring floor) run headless background wakes; desktop hosts run while-running tasks (1-minute floor) with closed-app relaunch recorded as a dated gap. **No web background wake:** Browsers cannot wake closed tabs to run headless app code, so background work is refused on the web. |

## Batch and memory limits

| Limit | Value | Reason |
| --- | --- | --- |
| `EXACT_RECORDS` | 4096 | Exact copies and checks a whole batch before starting any work; language SDKs split larger bursts across turns with EXACT_AGAIN. |
| `EXACT_BYTES` | 16777216 | Exact copies and checks a whole batch before starting any work; larger data travels in parts, from a file, or as a handle. |
| `EXACT_KEPT_BYTES` | 268435456 | Temporary per-session cap on kept tables until step 3 replaces it with platform memory. |

## Hosts and languages

### Answer a resource

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.

### Answer an action

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.

### Several calls waiting

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): Ordinary app.ts runs one function at a time outside dataActor; a call waiting in fetch holds later calls.
- `app.ts` on macOS (2026-12-30): Ordinary app.ts runs one call at a time on macOS outside dataActor or module awaits.
- `app.ts` on iOS (2026-12-30): Ordinary app.ts runs one call at a time on iOS outside dataActor or module awaits.
- `app.ts` on Android (2026-12-30): Android runs app.ts HTTP calls on one sequential worker thread.
- `app.ts` on Web (2026-12-30): Ordinary app.ts on the web cannot call fetch without modules app-sources or dataActor.
- `app.ts` on Linux (2026-12-30): Linux runs app.ts calls one at a time on one worker thread.
- `app.ts` on Windows (2026-12-30): Windows runs app.ts calls one at a time on one worker thread.
- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.

### Send HTTP

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): Ordinary app.ts can send exact:http only from a sent mutation, not from a resource, outside dataActor.
- `app.ts` on macOS (2026-12-30): Ordinary app.ts can send exact:http only from a sent mutation, not from a resource, outside dataActor.
- `app.ts` on iOS (2026-12-30): Ordinary app.ts can send exact:http only from a sent mutation, not from a resource, outside dataActor.
- `app.ts` on Android (2026-12-30): Ordinary app.ts can send exact:http only from a sent mutation, not from a resource.
- `app.ts` on Web (2026-12-30): Ordinary app.ts on the web requires modules app-sources or dataActor to send HTTP.
- `app.ts` on Linux (2026-12-30): Ordinary app.ts on Linux can send exact:http only from a sent mutation, not from a resource.
- `app.ts` on Windows (2026-12-30): Ordinary app.ts on Windows can send exact:http only from a sent mutation, not from a resource.
- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.

### Direct functions

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Swift (`app.swift`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused |

**Gaps**

- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs direct functions is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs direct functions is in progress on the desktop lane.

### Tables

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on Linux (2026-12-30): Linux exact:table support is in progress on the desktop lane.
- `app.ts` on Windows (2026-12-30): Windows exact:table support is in progress on the desktop lane.
- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.

### Timers, clock, and random

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): Ordinary app.ts cannot await timers outside dataActor.
- `app.ts` on macOS (2026-12-30): Ordinary app.ts cannot await timers outside dataActor.
- `app.ts` on iOS (2026-12-30): Ordinary app.ts cannot await timers outside dataActor.
- `app.ts` on Android (2026-12-30): Ordinary app.ts cannot await timers outside dataActor.
- `app.ts` on Web (2026-12-30): Ordinary app.ts cannot await timers outside dataActor.
- `app.ts` on Linux (2026-12-30): Ordinary app.ts cannot await timers outside dataActor.
- `app.ts` on Windows (2026-12-30): Ordinary app.ts cannot await timers outside dataActor.
- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.

### App life

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): Ordinary app.ts does not receive lifecycle or memory-warning streams.
- `app.ts` on macOS (2026-12-30): Ordinary app.ts does not receive lifecycle or memory-warning streams.
- `app.ts` on iOS (2026-12-30): Ordinary app.ts does not receive lifecycle or memory-warning streams.
- `app.ts` on Android (2026-12-30): Ordinary app.ts does not receive lifecycle or memory-warning streams.
- `app.ts` on Web (2026-12-30): Ordinary app.ts does not receive lifecycle or memory-warning streams.
- `app.ts` on Linux (2026-12-30): Ordinary app.ts does not receive lifecycle or memory-warning streams.
- `app.ts` on Windows (2026-12-30): Ordinary app.ts does not receive lifecycle or memory-warning streams.
- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.

### Secrets and hardware keys

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Refused | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): app.ts exact:secret is capped at 64 KiB and does not expose accessibility, unlock prompts, access groups, or hardware keys.
- `app.ts` on macOS (2026-12-30): app.ts exact:secret is capped at 64 KiB and does not expose accessibility, unlock prompts, access groups, or hardware keys.
- `app.ts` on iOS (2026-12-30): app.ts exact:secret is capped at 64 KiB and does not expose accessibility, unlock prompts, access groups, or hardware keys.
- `app.ts` on Android (2026-12-30): app.ts exact:secret is capped at 64 KiB and does not expose accessibility, unlock prompts, access groups, or hardware keys.
- `app.ts` on Linux (2026-12-30): app.ts exact:secret is capped at 64 KiB and does not expose hardware keys.
- `app.ts` on Windows (2026-12-30): app.ts exact:secret is capped at 64 KiB and does not expose TPM hardware keys.
- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier and TPM hardware keys are in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier and TPM hardware keys are in progress on the desktop lane.

### App folders, picked files, assets, and watch

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): Ordinary app.ts has no native folder paths, security-scoped picked files, or OS file watchers.
- `app.ts` on macOS (2026-12-30): Ordinary app.ts has no native folder paths, security-scoped picked files, or OS file watchers.
- `app.ts` on iOS (2026-12-30): Ordinary app.ts has no native folder paths, security-scoped picked files, or OS file watchers.
- `app.ts` on Android (2026-12-30): Ordinary app.ts has no native folder paths, security-scoped picked files, or OS file watchers.
- `app.ts` on Web (2026-12-30): Ordinary app.ts does not expose OPFS private files or bundled assets.
- `app.ts` on Linux (2026-12-30): Ordinary app.ts has no native folder paths or OS file watchers.
- `app.ts` on Windows (2026-12-30): Ordinary app.ts has no native folder paths or OS file watchers.
- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.

### Background work

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Refused | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): app.ts uses @exact/background module actions rather than compiled headless background sources.
- `app.ts` on macOS (2026-12-30): app.ts uses @exact/background module actions rather than compiled headless background sources.
- `app.ts` on iOS (2026-12-30): app.ts uses @exact/background module actions rather than compiled headless background sources.
- `app.ts` on Android (2026-12-30): app.ts uses @exact/background module actions rather than compiled headless background sources.
- `app.ts` on Linux (2026-12-30): app.ts uses @exact/background module actions rather than compiled headless background sources.
- `app.ts` on Windows (2026-12-30): app.ts uses @exact/background module actions rather than compiled headless background sources.
- `app.rs` on Linux (2026-12-30): Linux host carrier and closed-app background relaunch are on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier and closed-app background relaunch are on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier and closed-app background relaunch are on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier and closed-app background relaunch are on the desktop lane.

## Minimum OS requirements

| Language | Host | Minimum | Refusal |
| --- | --- | --- | --- |
| `app.swift` | macOS | 15.0 | app.swift requires macOS 15.0 or later; set host.macos.minimumOS to "15.0" or later in app.json. |
| `app.swift` | iOS | 18.0 | app.swift requires iOS 18.0 or later; set host.ios.minimumOS to "18.0" or later in app.json. |
