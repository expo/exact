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
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

### Answer an action

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

### Several calls waiting

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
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
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

### Send HTTP

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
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
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

### Direct functions

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused |

**Gaps**

- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs direct functions is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs direct functions is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c direct functions is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c direct functions is in progress on the desktop lane.
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp direct functions is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp direct functions is in progress on the desktop lane.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig direct functions is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig direct functions is in progress on the desktop lane.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr direct functions is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr direct functions is in progress on the desktop lane.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood direct functions is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood direct functions is in progress on the desktop lane.

### Tables

| Language | exact test | macOS | iOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C (`app.c`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on Linux (2026-12-30): Linux exact:table support is in progress on the desktop lane.
- `app.ts` on Windows (2026-12-30): Windows exact:table support is in progress on the desktop lane.
- `app.rs` on Linux (2026-12-30): Linux host carrier for app.rs is in progress on the desktop lane.
- `app.rs` on Windows (2026-12-30): Windows host carrier for app.rs is in progress on the desktop lane.
- `app.c` on Linux (2026-12-30): Linux host carrier for app.c is in progress on the desktop lane.
- `app.c` on Windows (2026-12-30): Windows host carrier for app.c is in progress on the desktop lane.
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

## Minimum OS requirements

| Language | Host | Minimum | Refusal |
| --- | --- | --- | --- |
| `app.swift` | macOS | 15.0 | app.swift requires macOS 15.0 or later; set host.macos.minimumOS to "15.0" or later in app.json. |
| `app.swift` | iOS | 18.0 | app.swift requires iOS 18.0 or later; set host.ios.minimumOS to "18.0" or later in app.json. |
