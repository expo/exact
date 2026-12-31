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
| Collections beside app code | Declare Contract collections beside app code, reading rows and writing updates through the engine. | `none` | **Static web, Windows, and watchOS:** Static web, Windows, and Apple Watch entries do not offer Contract collections for any app language. |
| Canvas and drawings | Combine app code with 2D/3D canvases, Rust worlds, surfaces, shaders, and host drawings. | `none` | **Host drawing models:** macOS uses worlds and surfaces rather than 2D export_draw!; Linux uses surfaces and host.linux.drawing rather than prebuilt game worlds; watchOS has no custom canvas surfaces. |
| Signed updates | Ship signed over-the-air updates for Contract and app.ts while pinning installed compiled app code by digest. | `none` | **Compiled code stays pinned by digest:** Updates cannot replace native machine code (LLP 1172.014 E7); any update that changes compiled code, its exported types, or its network grants is refused by its digest until a new binary ships. **Windows, watchOS, and hostless:** Windows, Apple Watch entries, and hostless exact test do not use delivery.json signed updates. |
| Background tasks and live activities | Run declared background_tasks and live activity press handlers in compiled app code without linking a JavaScript engine. | `none` | **iOS BGTaskScheduler:** Declared background_tasks and Live Activity press handlers use iOS BGTaskScheduler and ActivityKit; other hosts do not declare background_tasks. |
| Modules and Rust query crates | Combine app code with native modules, rust.module.package query crates, host.macos.store, and web modules app-sources. | `none` | **Single owner per source:** Each Contract source is answered by exactly one owner (compiled app code, app.ts, a Rust query crate, or host.macos.store); overlapping source names are refused. |
| Data actor beside app code | Run a TypeScript dataActor in app.ts beside compiled app code, including direct exact:app calls and session-reset cleanup. | `none` | **Host support for dataActor:** dataActor is supported on hostless exact test, macOS, iOS, and the web; Android, Linux, Windows, and watchOS do not offer dataActor for any language. |
| Build-time web rendering | Evaluate pure compiled app code sources natively for render=build and web.url_states pages while keeping impure sources live on render=client routes. | `none` | **Purity on build-time routes:** Build-time HTML rendering requires deterministic pure sources with no HTTP, clock, or cross-call state; impure sources run on render=client routes. |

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
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Works | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Works | Refused | Works | Works | Works |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Works | Refused | Refused |

### Answer an action

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Works | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Works | Refused | Works | Works | Works |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Works | Refused | Refused |

### Several calls waiting

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Works | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Works | Refused | Works | Works | Works |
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

### Send HTTP

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Works | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Works | Refused | Works | Works | Works |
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

### Direct functions

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Rust (`app.rs`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| Zig (`app.zig`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| Laser S (`app.lsr`) | Works | Works | Works | Refused | Works | Works | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Refused | Refused | Works | Works | Works |
| Swift (`app.swift`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused | Refused |

### Tables

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Works | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Works | Refused | Works | Works | Works |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Works | Refused | Refused |

### Keep a table past a turn

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Works | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Works | Refused | Works | Works | Works |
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

### Tables larger than 16 MiB

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Refused | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Refused | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Refused | Works | Works |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Refused | Works | Works |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Refused | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Works | Refused | Refused | Works | Works |
| Swift (`app.swift`) | Works | Works | Works | Works | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Works | Refused | Refused | Refused |

### Collections beside app code

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Works | Refused | Works | Refused |
| Rust (`app.rs`) | Works | Works | Works | Refused | Works | Refused | Works | Refused |
| C (`app.c`) | Works | Works | Works | Refused | Works | Refused | Works | Refused |
| C++ (`app.cpp`) | Works | Works | Works | Refused | Works | Refused | Works | Refused |
| Zig (`app.zig`) | Works | Works | Works | Refused | Works | Refused | Works | Refused |
| Laser S (`app.lsr`) | Works | Works | Works | Refused | Works | Refused | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Refused | Refused | Refused | Works | Refused |
| Swift (`app.swift`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Gap (2026-12-30) | Refused | Refused | Refused |

**Gaps**

- `app.ts` on macOS (2026-12-30): Origin collections on macOS cannot run app.ts yet; use app.rs or app.c.
- `app.ts` on iOS (2026-12-30): Origin collections on iOS cannot run app.ts yet; use app.rs or app.c.
- `app.swift` on exact test (2026-12-30): Swift lane verifies app.swift beside Contract collections.
- `app.swift` on macOS (2026-12-30): Swift lane verifies app.swift beside Contract collections on macOS.
- `app.swift` on iOS (2026-12-30): Swift lane verifies app.swift beside Contract collections on iOS.
- `app.kt` on Android (2026-12-30): Kotlin lane verifies app.kt beside Contract collections on Android.

### Canvas and drawings

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Refused | Works | Works | Refused | Works | Works | Works | Works |
| Rust (`app.rs`) | Refused | Works | Works | Refused | Works | Works | Works | Works |
| C (`app.c`) | Refused | Works | Works | Refused | Works | Works | Works | Works |
| C++ (`app.cpp`) | Refused | Works | Works | Refused | Works | Works | Works | Works |
| Zig (`app.zig`) | Refused | Works | Works | Refused | Works | Works | Works | Works |
| Laser S (`app.lsr`) | Refused | Works | Works | Refused | Works | Works | Works | Refused |
| Blood (`app.blood`) | Refused | Works | Works | Refused | Refused | Works | Works | Works |
| Swift (`app.swift`) | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Refused |

**Gaps**

- `app.swift` on macOS (2026-12-30): Swift lane verifies app.swift beside canvases and worlds on macOS.
- `app.swift` on iOS (2026-12-30): Swift lane verifies app.swift beside canvases and worlds on iOS.
- `app.kt` on Android (2026-12-30): Kotlin lane verifies app.kt beside canvases and surfaces on Android.
- `app.kt` on Web (2026-12-30): Kotlin lane verifies app.kt beside canvases and shaders on the web.

### Signed updates

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Refused | Works | Works | Refused | Works | Works | Works | Refused |
| Rust (`app.rs`) | Refused | Works | Works | Refused | Works | Works | Works | Refused |
| C (`app.c`) | Refused | Works | Works | Refused | Works | Works | Works | Refused |
| C++ (`app.cpp`) | Refused | Works | Works | Refused | Works | Works | Works | Refused |
| Zig (`app.zig`) | Refused | Works | Works | Refused | Works | Works | Works | Refused |
| Laser S (`app.lsr`) | Refused | Works | Works | Refused | Works | Works | Works | Refused |
| Blood (`app.blood`) | Refused | Works | Works | Refused | Refused | Works | Works | Refused |
| Swift (`app.swift`) | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Refused |

**Gaps**

- `app.swift` on macOS (2026-12-30): Swift lane verifies app.swift with delivery.json signed updates on macOS.
- `app.swift` on iOS (2026-12-30): Swift lane verifies app.swift with delivery.json signed updates on iOS.
- `app.kt` on Android (2026-12-30): Kotlin lane verifies app.kt with delivery.json signed updates on Android.
- `app.kt` on Web (2026-12-30): Kotlin lane verifies app.kt with delivery.json signed updates on the web.

### Background tasks and live activities

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Refused | Refused | Works | Refused | Refused | Refused | Refused | Refused |
| Rust (`app.rs`) | Refused | Refused | Works | Refused | Refused | Refused | Refused | Refused |
| C (`app.c`) | Refused | Refused | Works | Refused | Refused | Refused | Refused | Refused |
| C++ (`app.cpp`) | Refused | Refused | Works | Refused | Refused | Refused | Refused | Refused |
| Zig (`app.zig`) | Refused | Refused | Works | Refused | Refused | Refused | Refused | Refused |
| Laser S (`app.lsr`) | Refused | Refused | Works | Refused | Refused | Refused | Refused | Refused |
| Blood (`app.blood`) | Refused | Refused | Works | Refused | Refused | Refused | Refused | Refused |
| Swift (`app.swift`) | Refused | Refused | Gap (2026-12-30) | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused | Refused |

**Gaps**

- `app.swift` on iOS (2026-12-30): Swift lane verifies app.swift with background_tasks and live activity press handlers on iOS.

### Modules and Rust query crates

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Refused | Works | Works | Works | Works |
| Rust (`app.rs`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C (`app.c`) | Works | Works | Works | Works | Works | Works | Works | Works |
| C++ (`app.cpp`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Zig (`app.zig`) | Works | Works | Works | Works | Works | Works | Works | Works |
| Laser S (`app.lsr`) | Works | Works | Works | Works | Works | Works | Works | Refused |
| Blood (`app.blood`) | Works | Works | Works | Works | Refused | Works | Works | Works |
| Swift (`app.swift`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Refused |

**Gaps**

- `app.swift` on exact test (2026-12-30): Swift lane verifies app.swift beside modules and Rust query crates.
- `app.swift` on macOS (2026-12-30): Swift lane verifies app.swift beside modules and host.macos.store on macOS.
- `app.swift` on iOS (2026-12-30): Swift lane verifies app.swift beside modules and Rust query crates on iOS.
- `app.swift` on watchOS (2026-12-30): Swift lane verifies app.swift beside modules on watchOS.
- `app.kt` on Android (2026-12-30): Kotlin lane verifies app.kt beside native modules and Rust query crates on Android.
- `app.kt` on Web (2026-12-30): Kotlin lane verifies app.kt beside web modules app-sources.

### Data actor beside app code

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Works | Works | Works | Refused | Refused | Works | Refused | Refused |
| Rust (`app.rs`) | Works | Works | Works | Refused | Refused | Works | Refused | Refused |
| C (`app.c`) | Works | Works | Works | Refused | Refused | Works | Refused | Refused |
| C++ (`app.cpp`) | Works | Works | Works | Refused | Refused | Works | Refused | Refused |
| Zig (`app.zig`) | Works | Works | Works | Refused | Refused | Works | Refused | Refused |
| Laser S (`app.lsr`) | Works | Works | Works | Refused | Refused | Works | Refused | Refused |
| Blood (`app.blood`) | Works | Works | Works | Refused | Refused | Works | Refused | Refused |
| Swift (`app.swift`) | Gap (2026-12-30) | Gap (2026-12-30) | Gap (2026-12-30) | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Refused | Gap (2026-12-30) | Refused | Refused |

**Gaps**

- `app.swift` on exact test (2026-12-30): Swift lane verifies app.swift beside dataActor in app.ts.
- `app.swift` on macOS (2026-12-30): Swift lane verifies app.swift beside dataActor in app.ts on macOS.
- `app.swift` on iOS (2026-12-30): Swift lane verifies app.swift beside dataActor in app.ts on iOS.
- `app.kt` on Web (2026-12-30): Kotlin lane verifies app.kt beside dataActor in app.ts on the web.

### Build-time web rendering

| Language | exact test | macOS | iOS | watchOS | Android | Web | Linux | Windows |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TypeScript (`app.ts`) | Refused | Refused | Refused | Refused | Refused | Works | Refused | Refused |
| Rust (`app.rs`) | Refused | Refused | Refused | Refused | Refused | Works | Refused | Refused |
| C (`app.c`) | Refused | Refused | Refused | Refused | Refused | Works | Refused | Refused |
| C++ (`app.cpp`) | Refused | Refused | Refused | Refused | Refused | Works | Refused | Refused |
| Zig (`app.zig`) | Refused | Refused | Refused | Refused | Refused | Works | Refused | Refused |
| Laser S (`app.lsr`) | Refused | Refused | Refused | Refused | Refused | Works | Refused | Refused |
| Blood (`app.blood`) | Refused | Refused | Refused | Refused | Refused | Works | Refused | Refused |
| Swift (`app.swift`) | Refused | Refused | Refused | Refused | Refused | Refused | Refused | Refused |
| Kotlin (`app.kt`) | Refused | Refused | Refused | Refused | Refused | Gap (2026-12-30) | Refused | Refused |

**Gaps**

- `app.kt` on Web (2026-12-30): Kotlin lane adds native build-time evaluation for app.kt on render=build web pages.

## Minimum OS requirements

| Language | Host | Minimum | Refusal |
| --- | --- | --- | --- |
| `app.swift` | macOS | 15.0 | app.swift requires macOS 15.0 or later; set host.macos.minimumOS to "15.0" or later in app.json. |
| `app.swift` | iOS | 18.0 | app.swift requires iOS 18.0 or later; set host.ios.minimumOS to "18.0" or later in app.json. |
| `app.swift` | watchOS | 26.0 | app.swift on watchOS requires watchOS 26.0 or later. |
