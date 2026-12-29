# LLP 1278: App modules in Blood

**Type:** RFC
**Status:** Draft. The trial of step 1 passed. Step 2 waits for an app that needs Blood.
**Systems:** App modules, module schema and runtime, web publisher, platform builders
**Related:** LLP 1172 P9, P12 and P14, LLP 1172.008.003 D3, D6, LLP 1177.023 D1, LLP 1207 D6, LLP 1208, LLP 1229 D1
**Scope:** An app author writes the provider of an app module in Blood where they could write it in Rust. The trial repeats the engine of `apps/reversi`; no app needs Blood yet, and step 2 names the first one that does. Contract and `app.ts` do not change.

## Summary

[Blood](https://github.com/anomalyco/blood) is a compiled language with checked
ownership and no garbage collector. This document says how an app module could be
written in it, what a trial showed, and why the work stops there for now.

- **It works.** The engine of `apps/reversi`, written in Blood, plays the same moves
  as the one in Rust, at the same speed. Its module is 1.4 times as large.
- **No app needs it yet.** Blood was not faster than Rust, and Exact would support,
  document and test another language. Step 2 waits for a named app whose author
  gains something that Rust does not give.
- **If it is built, the web comes first.** There a provider runs in a sandbox. A
  native release refuses Blood until it meets
  [D8](#d8-a-release-refuses-a-native-provider).

Blood is pre-alpha and promises no compatibility before 1.0.

## Problem

Contract has the screens and `app.ts` the ordinary logic. What neither expresses
well goes to a compiled module: a search, a codec or a simulation. Shared across
hosts, such a module is Rust today. An author who works in Blood has to write
Rust or Swift around a Blood library, and repeat the types, the text encoding,
the memory rules and the error handling by hand on each host.

The module's declaration already has all of that, so Exact can generate it. That
saves work only for an author who prefers Blood, and no app in this repository uses it.

## Evidence

### A small provider

Blood 0.0.26 on an M-series Mac. The provider keeps a list of words and has three
operations: `add`, `find`, and `fail`, which reads past the end of the list. A second
file has what Exact would generate from
`module.contract`: argument types, JSON in both directions, and five C functions.

| Target | Library | Result |
|---|---|---|
| macOS arm64 | static | 827 KB; adds 384 KB to a stripped C program; ran |
| iOS arm64 and simulator | static | Built; not run |
| Android arm64 | shared | 274 KB, 16 KB pages, needs only `libc` and `libdl`; built, not run |
| `wasm32-unknown-unknown` | module | 160 KB, 57 KB with Brotli, no imports; ran |
| Linux x86-64, Windows x86-64 | shared | Not linked: the Mac had no libraries for either system |

What the runs showed:

- **State.** Words that one call added were there in the next, and a second
  session had its own list.
- **A refusal** arrived with the author's text, and arguments that do not match
  the declaration were refused.
- **A trap.** Reading past the end returned to the caller on macOS with a trap
  code, and the process continued. On the web it threw. On both, later calls to
  that session found no state, and on macOS a new session worked.
- **Threads.** A session's state belongs to the thread that opened it. A call from
  another thread found no session.
- **Symbols.** The static library exposed 2,798 names. With `--rt-prefix` it
  exposed ten: the five functions, and five of the runtime under the module's name.
- **Cost of a call.** 2 µs for a small call on macOS, with JSON both ways.
- **Build time.** 9 to 19 s for the first build of a target on a busy machine,
  1 s for a repeat and 0.5 s to check an edit.

### The engine of Reversi

The engine, its provider and the adapter are 326 lines of Blood. The Rust engine and
its provider are 393 lines with their comments, and Exact generates its adapter.

| Measure | Limit | Result |
|---|---|---|
| Same answer: 3,270 searches in 100 games, limited to 5,000 positions | all | all, with the same depth and number of positions |
| Same answer: a whole game at each level through the adapter, in a worker of desktop Chrome | all | all 99 replies |
| Slowest move on "Hard", a quiet M4 Pro, 107 searches | 1.25 × Rust | 151 ms and 149 ms, 1.01 × |
| Slowest move on "Hard" in Chrome, a busy Mac, 37 replies | 1.25 × Rust | 850 ms and 805 ms, 1.06 × |
| Module with Brotli | 1.5 × Rust | 58.1 KB and 42.0 KB, 1.38 × |

Without the adapter and its JSON, the Blood engine is the smaller one: 7.9 KB and
10.2 KB. The difference is in the text encoding.

**Updates.** The source, written for 0.0.26, also compiled with each release from
0.0.21 without a change, and all six modules gave the same answers for one game.
This says less than it seems: the module uses integers, records, lists and JSON, and
no service of the system.

**Not measured:** a phone, Linux, Windows, other browsers, `bytes`, optional values,
Blood's own encoding of enums, streams, cancellation, peak memory, two modules in one
app and a crash report.

## Decisions

### D1. Blood is a language for app modules

A Blood provider answers the `async` and `read` operations of
`module.contract`, as a Rust one does (LLP 1172.008.003 D3). Contract and
`app.ts` call both in the same way.

- **Not for screens.** Contract is the primary surface (LLP 1207 D6). Blood's own
  UI library draws its own controls, so an app would lose the platform's text
  input, accessibility and layout.
- **Not for ordinary logic.** `app.ts` reloads without a restart and updates over
  the air. Compiled code does neither.
- **Not for data crates or games.** Their interfaces are Rust traits and generics.

### D2. One folder, beside the one for Rust

The provider is `modules/<slug>/blood/provider.blood`, with a `package.blood`.

- **On the web,** a script names it: `export * from "exact:blood"` ([D6](#d6-the-web-uses-the-worker-that-rust-has)).
- **On a native host,** the module's own provider for that host comes first, then
  `rust/`, then `blood/`.

A module can therefore have both `rust/` and `blood/`. An app that uses Blood on the
web can release its native apps with Rust while D8 refuses Blood there. Its author
then keeps two implementations. A host that does not select `blood/` needs no Blood
compiler, no higher minimum version and no extra byte.

```blood
namespace words

pub struct Provider { words: Vec<str> }

pub fn Provider.new() -> Provider { Provider { words: Vec.new<str>() } }

pub fn Provider.find(mut p: Provider, move args: words.api.FindArgs) -> Vec<str>
    fails { words.api.Declined }
{
    p.words.filter { word => word.starts_with(args.query) }
}
```

The package's `caps` list is empty. The author's code then has no files, network
or clock on any host, as on the web. A grant for one of them is a later decision.

### D3. Exact generates a Blood adapter with five C functions

```c
uint64_t exact_open(void);
uint32_t exact_call(uint64_t session, const uint8_t *operation, size_t operation_length,
                    const uint8_t *fields, size_t fields_length);
uint64_t exact_output_length(uint64_t session);
void exact_output(uint64_t session, uint8_t *into, size_t length);
void exact_close(uint64_t session);
```

`exact_call` answers 1 with a result, 0 with the reason of a refusal, and 2 when
the session has no state. The caller owns every buffer that it passes, and Blood
keeps the output until the next call. No memory changes its owner. On the web the
caller gets room for the arguments from Blood's `blood_alloc`, and frees it.

The caller trusts no number from the module. It refuses an output longer than the
module's memory limit before it makes room for it.

These functions are private to Exact. They can change with any release, and no
guide describes them.

The adapter is in Blood, not Rust. A Rust one would need a static library, which
Blood does not build for Android or Windows, and would add a second standard
library to each module.

Each host reaches these functions through the entry points that it has for a Rust
provider: Swift on iOS and macOS, the generated class on Android, and the program's
loader on Linux and Windows. The part between is C, which Blood compiles into the
shared library with `c_sources`. Keep one such file for each host, not one for
each module.

### D4. Values cross as JSON

A Blood provider uses the text that a Rust one does, so the module door, the plan
and the checks stay the same. The adapter's own encoding is generated from the
declaration, field by field. It does not use Blood's derived JSON for enums and
optional values until a test shows that both sides agree on them.

### D5. A trap ends the session's module

Blood returns 0 to C after a trap, and 0 is also a refusal. The C part reads the trap
code after each call, on the same thread, and gives the host its own answer, 3, so no
host calls Blood's runtime. A trap retires the module
for the session and reports its text to the console, as a Rust panic does.

Not every fault is a trap. A call that used up the stack ended the test program on
macOS, so on a native host it would end the app.

Each session opens, calls and closes its provider on one thread. Exact already
runs a provider so. The provider cannot answer later from another thread, and a
running call does not see that it was cancelled. Both match Rust on the web.

### D6. The web uses the worker that Rust has

The author writes one line in `web/index.ts`:

```ts
export * from "exact:blood";
```

The build publishes the module and its provider script as for `exact:rust`
(LLP 1172.008.003 D3). The same worker runs it, under the same policy: no imports,
one call at a time, 60 visible seconds for a call and 256 MiB of memory. Only the
functions that pass text differ, so the worker takes them from the generated script.

The sandbox protects the page and not the answer. A program that Blood's checker
wrongly accepts can damage the module's own memory and then answer wrongly without a
trap, until the session ends. The build's warning says so.

Blood refuses `--max-memory` in a package. Exact passes it through the linker that
`BLOOD_WASM_LD` names. A module built so refused to grow past the limit. The build
also reads the limit back from the module and refuses one without it.

### D7. Exact accepts one Blood version

Blood had six releases in the six days to 2026-12-28. The notes of at least four
list breaking changes. Each Exact release names one Blood version and its checksum. The build
refuses another one, and names the command that installs the right one. Exact does
not download a compiler.

A published module contains all that it needs, so a later change of Blood does not
affect it. The adapter is generated, so a change of Blood changes one generator and not each
app. The author's own code can still need changes with each update. The guide says
so before it shows any code.

### D8. A release refuses a native provider

Blood's authors state that the
[ownership checker still accepts some unsafe programs](https://github.com/anomalyco/blood/blob/v0.0.26/.github/SECURITY.md).
On the web such a fault stays inside the module's own memory. On a native host it
can damage the app's memory.

- **Web:** a release can use Blood, with the warning of D6.
- **Native:** `exact dev` can use it. A release build refuses it and gives this reason.

The refusal ends for one host when all of these hold there:

1. Blood is stable, and states no known gap in its ownership checker.
2. A provider that uses each type of a declaration has run on that host, on a real
   device for a phone, with random and malformed arguments, two Blood modules and one
   Rust module in one app, and a measured peak of memory.
3. A stack overflow has a tested result that the guide states, and a crash report
   names the module and the line.
4. An app's Blood code has gone through three updates with breaking changes, and the
   work for each is recorded.

### D9. Reload stays as it is

An edit rebuilds the module and restarts the app, or reloads the page (LLP 1229
D1). Blood can also replace native code in a running program. LLP 1229 refuses
that on every host, and this RFC does not change it.

### D10. The minimum versions rise

| System | Blood 0.0.26 | Exact |
|---|---|---|
| iOS | 17.4 | `host.ios.minimumOS` |
| macOS | 15.0 | 14.0 by default |
| Android | API 28 | API 29 |

An app with a Blood module has to set the higher minimum. The build refuses a
lower one, because the module could need a function that the system does not have.

## Steps

Each step lands by itself and stops the work if its measure fails.

1. **A trial outside the product.** Done. [Evidence](#the-engine-of-reversi) has the
   limits and the results.
2. **An app that needs it.** Name the app, the module and what its author gains over
   Rust, for example an existing Blood library. Write that module by hand, as in
   step 1, and take it through three Blood updates with breaking changes. Continue if
   the app keeps the module and no update takes more than a day, the author's code
   and the adapter together.
3. **The web.** Generate the adapter, build it and accept `exact:blood`. The tests of
   Rust on the web run against a Blood provider too. An app without Blood publishes
   the same bytes as before.
4. **Native hosts.** Start with the first host for which conditions 1 and 4 of D8
   hold. Before that, Exact would build what no app can release.

Add `bytes`, streams and cancellation only when an app needs them.

## When to withdraw this

Withdraw the proposal if step 2 has named no app by 2027-06-30, or if its module fails
the measure there. After step 3, withdraw it if the only app with a Blood module stops
using it. Published pages keep working, and an app that builds again needs its
provider in Rust or TypeScript.

## Alternatives

- **Do nothing.** An author can link a Blood library from a Swift or Rust provider
  today. This costs Exact nothing, and leaves the work in [Problem](#problem) to
  each author.
- **A public C and WebAssembly interface for any language.** The author, or a tool
  outside Exact, would write the adapter. Exact would not depend on Blood's changes,
  and C and C++ could use the same interface. It needs a first user too, and it would
  fix a design that one language has tried. Choose it instead of D3 if the app of
  step 2 is in another language, or if two languages have a named app.
- **Native hosts first.** They have more uses for compiled code, but there a fault
  of a pre-alpha compiler can end the app.
- **Refuse web releases too until Blood 1.0.** This avoids wrong answers in a public
  page. The author can judge that risk for one module, and the warning states it.

## Decisions for the owner

1. **Which app needs a module in Blood?** Without one, the work stops here. The
   recommendation is to stop, and to keep this document for the first app that does.
2. **May a web release use Blood before 1.0?** The recommendation is yes, with the
   warning. It needs no answer before step 3.

## Sources

Blood 0.0.26: [targets](https://github.com/anomalyco/blood/blob/v0.0.26/docs/targets.md),
[C and WebAssembly](https://github.com/anomalyco/blood/blob/v0.0.26/docs/guide/ffi.md),
[traps](https://github.com/anomalyco/blood/blob/v0.0.26/docs/guide/traps.md) and
[releases](https://github.com/anomalyco/blood/releases).
