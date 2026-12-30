<!-- Generated from app-library/tables/capabilities.toml (P15). Edit the table, never this file. -->

# App code capabilities

What app code beside `app.contract` can do across languages and hosts. TypeScript (`app.ts`) sets the floor for compiled code and never its limit: native compiled code can do what the host permits, and places where ordinary `app.ts` lacks a capability are recorded as gaps.

## Capabilities

| Capability | What it does | Grant | Limits |
| --- | --- | --- | --- |
| Answer a resource | Answer a declared Contract resource from app code. | `none` | **WebAssembly batch limits:** Native hosts have no batch size or record-count limit of Exact's own; WebAssembly caps each turn batch at 4,096 records and 16 MiB because batches copy across linear memory. |
| Answer an action | Answer a Contract mutation sent by an action from app code. | `none` | **WebAssembly batch limits:** Native hosts have no batch size or record-count limit of Exact's own; WebAssembly caps each turn batch at 4,096 records and 16 MiB because batches copy across linear memory. |
| Several calls waiting | Keep one or more calls waiting for replies without delaying other calls of the same app. | `none` | **One turn thread per library:** App state is single-threaded so turns never race; calls interleave at await points. |
| Send HTTP | Send HTTP requests from a resource or action through Exact under declared net.fetch grants. | `net.fetch <origin>` | **Concurrent requests:** On native hosts no limit of Exact's own; up to 100 connections per host to an HTTP/1.1 server on Apple, Linux, Windows and older Android (API 29–30), and the browser's connection pool on the web. **16 MiB per reply on the web:** On native hosts request and reply bodies have no limit of Exact's own (bounded only by host memory); web caps turn batches and replies at 16 MiB for WebAssembly memory until step 5 streams bodies in parts. **No redirects on the web:** Browsers follow redirects before page code can check the destination against net.fetch grants. **No net.fetch local-network on the web:** A web page cannot resolve addresses to identify hosts on the local network. |
| Direct functions | Call a synchronous compiled function from app.ts over typed records and tables without a turn. | `none` | **At most 8 parameters:** Direct C trampolines pass a fixed stack array of DirectArg slots. **No session state or host I/O:** Direct functions run on the caller's thread without a turn so they cannot re-enter TypeScript or hold a session. |
| Tables | Build, edit, share without a copy, return, and keep flat-record IBSL v1 tables across turns and threads. | `none` | **At most 64 columns per row:** IBSL v1 encodes column nullability in a 64-bit mask per row. **4 GiB per table:** IBSL v1 stores section and string offsets as 32-bit unsigned integers; native hosts add no limit of Exact's own beyond host memory. **16 MiB per table and 256 MiB kept on the web:** WebAssembly linear memory is 32-bit and browser tabs cap memory; web copies tables across linear memory once. |
| Keep a table past a turn | Keep a received IBSL v1 table alive across later turns and release it cleanly on close. | `none` | **256 MiB kept on the web:** Native hosts keep whatever memory allows; WebAssembly caps total kept bytes per open library at 256 MiB. |
| Tables larger than 16 MiB | Send and return IBSL v1 tables larger than 16 MiB without any Exact size limit on native hosts. | `none` | **4 GiB per table on native hosts:** IBSL v1 stores section and string offsets as 32-bit unsigned integers; native hosts add no cap of Exact's own beyond host memory. **16 MiB per WebAssembly batch:** WebAssembly linear memory is 32-bit and shared with the library; batches exceeding 16 MiB fail with a WebAssembly memory limit error. |

## WebAssembly memory limits

Native hosts impose no batch size, record count, or kept-table limit of Exact's own; tables are limited only by IBSL v1's 32-bit offsets (4 GiB) and host memory.

| Limit | Value | Reason |
| --- | --- | --- |
| `EXACT_WASM_RECORDS` | 4096 | WebAssembly copies a batch across linear memory; splitting bursts with EXACT_AGAIN keeps WebAssembly scratch allocations bounded. |
| `EXACT_WASM_BYTES` | 16777216 | WebAssembly linear memory is 32-bit and shared with the library; capping one batch bounds copies through exact_reserve. |
| `EXACT_WASM_KEPT_BYTES` | 268435456 | Browser tabs cap heap and WebAssembly memory; bounding kept tables stops a page from exhausting browser memory. |

## Hosts and languages

### Answer a resource

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Gap (2026-12-30) | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.cpp` on watchOS (2026-12-30): watchOS build for app.cpp is in progress.
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on watchOS (2026-12-30): watchOS build for app.zig is in progress.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on watchOS (2026-12-30): watchOS build for app.lsr is in progress.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on watchOS (2026-12-30): watchOS build for app.blood is in progress.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

### Answer an action

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Gap (2026-12-30) | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.cpp` on watchOS (2026-12-30): watchOS build for app.cpp is in progress.
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on watchOS (2026-12-30): watchOS build for app.zig is in progress.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on watchOS (2026-12-30): watchOS build for app.lsr is in progress.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on watchOS (2026-12-30): watchOS build for app.blood is in progress.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

### Several calls waiting

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Gap (2026-12-30) | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): Ordinary app.ts runs one function at a time outside dataActor; a call waiting in fetch holds later calls.
- `app.ts` on macOS (2026-12-30): Ordinary app.ts runs one call at a time on macOS outside dataActor or module awaits.
- `app.ts` on iOS (2026-12-30): Ordinary app.ts runs one call at a time on iOS outside dataActor or module awaits.
- `app.ts` on Android (2026-12-30): Android runs app.ts HTTP calls on one sequential worker thread.
- `app.ts` on Web (2026-12-30): Ordinary app.ts on the web cannot call fetch without modules app-sources or dataActor.
- `app.ts` on Linux (2026-12-30): Linux runs app.ts calls one at a time on one worker thread.
- `app.ts` on Windows (2026-12-30): Windows runs app.ts calls one at a time on one worker thread.
- `app.cpp` on watchOS (2026-12-30): watchOS build for app.cpp is in progress.
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on watchOS (2026-12-30): watchOS build for app.zig is in progress.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on watchOS (2026-12-30): watchOS build for app.lsr is in progress.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on watchOS (2026-12-30): watchOS build for app.blood is in progress.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

### Send HTTP

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Gap (2026-12-30) | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): Ordinary app.ts can send exact:http only from a sent mutation, not from a resource, outside dataActor.
- `app.ts` on macOS (2026-12-30): Ordinary app.ts can send exact:http only from a sent mutation, not from a resource, outside dataActor.
- `app.ts` on iOS (2026-12-30): Ordinary app.ts can send exact:http only from a sent mutation, not from a resource, outside dataActor.
- `app.ts` on Android (2026-12-30): Ordinary app.ts can send exact:http only from a sent mutation, not from a resource.
- `app.ts` on Web (2026-12-30): Ordinary app.ts on the web requires modules app-sources or dataActor to send HTTP.
- `app.ts` on Linux (2026-12-30): Ordinary app.ts on Linux can send exact:http only from a sent mutation, not from a resource.
- `app.ts` on Windows (2026-12-30): Ordinary app.ts on Windows can send exact:http only from a sent mutation, not from a resource.
- `app.cpp` on watchOS (2026-12-30): watchOS build for app.cpp is in progress.
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on watchOS (2026-12-30): watchOS build for app.zig is in progress.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on watchOS (2026-12-30): watchOS build for app.lsr is in progress.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on watchOS (2026-12-30): watchOS build for app.blood is in progress.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

### Direct functions

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Rust (`app.rs`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Refused | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| C++ (`app.cpp`) | Works | Works | Works | Refused | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Works | Works | Works | Refused | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Works | Works | Works | Refused | Works | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Works | Works | Works | Refused | Refused | Works | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused | Refused |

**Gaps**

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

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Works | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Works | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Works | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Gap (2026-12-30) | Works | Works | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.cpp` on exact test (2026-12-30): Zero-copy table handover for app.cpp is in progress.
- `app.cpp` on watchOS (2026-12-30): watchOS build for app.cpp is in progress.
- `app.cpp` on Web (2026-12-30): Zero-copy table handover for app.cpp is in progress.
- `app.cpp` on Linux (2026-12-30): Linux host carrier for app.cpp is in progress on the desktop lane.
- `app.cpp` on Windows (2026-12-30): Windows host carrier for app.cpp is in progress on the desktop lane.
- `app.zig` on exact test (2026-12-30): Zero-copy table handover for app.zig is in progress.
- `app.zig` on watchOS (2026-12-30): watchOS build for app.zig is in progress.
- `app.zig` on Web (2026-12-30): Zero-copy table handover for app.zig is in progress.
- `app.zig` on Linux (2026-12-30): Linux host carrier for app.zig is in progress on the desktop lane.
- `app.zig` on Windows (2026-12-30): Windows host carrier for app.zig is in progress on the desktop lane.
- `app.lsr` on exact test (2026-12-30): Zero-copy table handover for app.lsr is in progress.
- `app.lsr` on watchOS (2026-12-30): watchOS build for app.lsr is in progress.
- `app.lsr` on Web (2026-12-30): Zero-copy table handover for app.lsr is in progress.
- `app.lsr` on Linux (2026-12-30): Linux host carrier for app.lsr is in progress on the desktop lane.
- `app.lsr` on Windows (2026-12-30): Windows host carrier for app.lsr is in progress on the desktop lane.
- `app.blood` on exact test (2026-12-30): Zero-copy table handover for app.blood is in progress.
- `app.blood` on watchOS (2026-12-30): watchOS build for app.blood is in progress.
- `app.blood` on Web (2026-12-30): Zero-copy table handover for app.blood is in progress.
- `app.blood` on Linux (2026-12-30): Linux host carrier for app.blood is in progress on the desktop lane.
- `app.blood` on Windows (2026-12-30): Windows host carrier for app.blood is in progress on the desktop lane.

### Keep a table past a turn

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Works | Refused | Refused |

**Gaps**

- `app.ts` on exact test (2026-12-30): Ordinary app.ts keeps no state between calls outside dataActor.
- `app.ts` on macOS (2026-12-30): Ordinary app.ts keeps no state between calls on macOS outside dataActor.
- `app.ts` on iOS (2026-12-30): Ordinary app.ts keeps no state between calls on iOS outside dataActor.
- `app.ts` on watchOS (2026-12-30): Ordinary app.ts keeps no state between calls on watchOS outside dataActor.
- `app.ts` on Android (2026-12-30): Ordinary app.ts keeps no state between calls on Android outside dataActor.
- `app.ts` on Web (2026-12-30): Ordinary app.ts forbids top-level mutable state on the web outside dataActor.
- `app.ts` on Linux (2026-12-30): Ordinary app.ts keeps no state between calls on Linux outside dataActor.
- `app.ts` on Windows (2026-12-30): Ordinary app.ts keeps no state between calls on Windows outside dataActor.
- `app.cpp` on exact test (2026-12-30): Kept table suite program for app.cpp is in progress.
- `app.cpp` on macOS (2026-12-30): Kept table support for app.cpp is in progress.
- `app.cpp` on iOS (2026-12-30): Kept table support for app.cpp is in progress.
- `app.cpp` on watchOS (2026-12-30): Kept table support for app.cpp is in progress.
- `app.cpp` on Android (2026-12-30): Kept table support for app.cpp is in progress.
- `app.cpp` on Web (2026-12-30): Kept table support for app.cpp is in progress.
- `app.cpp` on Linux (2026-12-30): Kept table support for app.cpp is in progress.
- `app.cpp` on Windows (2026-12-30): Kept table support for app.cpp is in progress.
- `app.zig` on exact test (2026-12-30): Kept table suite program for app.zig is in progress.
- `app.zig` on macOS (2026-12-30): Kept table support for app.zig is in progress.
- `app.zig` on iOS (2026-12-30): Kept table support for app.zig is in progress.
- `app.zig` on watchOS (2026-12-30): Kept table support for app.zig is in progress.
- `app.zig` on Android (2026-12-30): Kept table support for app.zig is in progress.
- `app.zig` on Web (2026-12-30): Kept table support for app.zig is in progress.
- `app.zig` on Linux (2026-12-30): Kept table support for app.zig is in progress.
- `app.zig` on Windows (2026-12-30): Kept table support for app.zig is in progress.
- `app.lsr` on exact test (2026-12-30): Kept table suite program for app.lsr is in progress.
- `app.lsr` on macOS (2026-12-30): Kept table support for app.lsr is in progress.
- `app.lsr` on iOS (2026-12-30): Kept table support for app.lsr is in progress.
- `app.lsr` on watchOS (2026-12-30): Kept table support for app.lsr is in progress.
- `app.lsr` on Android (2026-12-30): Kept table support for app.lsr is in progress.
- `app.lsr` on Web (2026-12-30): Kept table support for app.lsr is in progress.
- `app.lsr` on Linux (2026-12-30): Kept table support for app.lsr is in progress.
- `app.lsr` on Windows (2026-12-30): Kept table support for app.lsr is in progress.
- `app.blood` on exact test (2026-12-30): Kept table suite program for app.blood is in progress.
- `app.blood` on macOS (2026-12-30): Kept table support for app.blood is in progress.
- `app.blood` on iOS (2026-12-30): Kept table support for app.blood is in progress.
- `app.blood` on watchOS (2026-12-30): Kept table support for app.blood is in progress.
- `app.blood` on Web (2026-12-30): Kept table support for app.blood is in progress.
- `app.blood` on Linux (2026-12-30): Kept table support for app.blood is in progress.
- `app.blood` on Windows (2026-12-30): Kept table support for app.blood is in progress.

### Tables larger than 16 MiB

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Refused | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Refused | Works | Works |
| C++ (`app.cpp`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| Zig (`app.zig`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| Laser S (`app.lsr`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| Blood (`app.blood`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Refused | Gap (2026-12-30) | Gap (2026-12-30) |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Refused | Refused | Refused |

**Gaps**

- `app.cpp` on exact test (2026-12-30): Large table support for app.cpp is in progress.
- `app.cpp` on macOS (2026-12-30): Large table support for app.cpp is in progress.
- `app.cpp` on iOS (2026-12-30): Large table support for app.cpp is in progress.
- `app.cpp` on watchOS (2026-12-30): Large table support for app.cpp is in progress.
- `app.cpp` on Android (2026-12-30): Large table support for app.cpp is in progress.
- `app.cpp` on Linux (2026-12-30): Large table support for app.cpp is in progress.
- `app.cpp` on Windows (2026-12-30): Large table support for app.cpp is in progress.
- `app.zig` on exact test (2026-12-30): Large table support for app.zig is in progress.
- `app.zig` on macOS (2026-12-30): Large table support for app.zig is in progress.
- `app.zig` on iOS (2026-12-30): Large table support for app.zig is in progress.
- `app.zig` on watchOS (2026-12-30): Large table support for app.zig is in progress.
- `app.zig` on Android (2026-12-30): Large table support for app.zig is in progress.
- `app.zig` on Linux (2026-12-30): Large table support for app.zig is in progress.
- `app.zig` on Windows (2026-12-30): Large table support for app.zig is in progress.
- `app.lsr` on exact test (2026-12-30): Large table support for app.lsr is in progress.
- `app.lsr` on macOS (2026-12-30): Large table support for app.lsr is in progress.
- `app.lsr` on iOS (2026-12-30): Large table support for app.lsr is in progress.
- `app.lsr` on watchOS (2026-12-30): Large table support for app.lsr is in progress.
- `app.lsr` on Android (2026-12-30): Large table support for app.lsr is in progress.
- `app.lsr` on Linux (2026-12-30): Large table support for app.lsr is in progress.
- `app.lsr` on Windows (2026-12-30): Large table support for app.lsr is in progress.
- `app.blood` on exact test (2026-12-30): Large table support for app.blood is in progress.
- `app.blood` on macOS (2026-12-30): Large table support for app.blood is in progress.
- `app.blood` on iOS (2026-12-30): Large table support for app.blood is in progress.
- `app.blood` on watchOS (2026-12-30): Large table support for app.blood is in progress.
- `app.blood` on Linux (2026-12-30): Large table support for app.blood is in progress.
- `app.blood` on Windows (2026-12-30): Large table support for app.blood is in progress.

## Minimum OS requirements

| Language | Host | Minimum | Refusal |
| --- | --- | --- | --- |
| `app.swift` | macOS | 15.0 | app.swift requires macOS 15.0 or later; set host.macos.minimumOS to "15.0" or later in app.json. |
| `app.swift` | iOS | 18.0 | app.swift requires iOS 18.0 or later; set host.ios.minimumOS to "18.0" or later in app.json. |
| `app.swift` | watchOS | 26.0 | app.swift on watchOS requires watchOS 26.0 or later. |
