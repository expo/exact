# Write app logic in Alien

An app's `app.aln` holds ordinary [Alien](https://github.com/alienlang/alien) 0.1.1 functions (with its collector) that Contract calls by name, as it calls [`app.ts`](typescript.md) and [`app.rs`](rust.md). Exact compiles `app.aln` to machine code on macOS, iOS, Android (`arm64-v8a` and `x86_64`), and Linux, and directly to plain WebAssembly on the web. An app with `app.aln` and no `app.ts` contains no JavaScript engine.

Use it when you want immutable-by-default data, algebraic data types, static capability checking (`!ffi`, `!dyn`), single-threaded cooperative `Task` continuations (`task-do`, `task-join-all`, `task-race`, `task-spawn`), and fast native or plain WebAssembly binaries. An app can combine `app.aln` with `app.ts` and small-runtime compiled languages (`app.rs`, `app.c`, `app.cpp`, `app.zig`, `app.lsr`, `app.blood`, `app.swift`); each source or direct function lives in one file. Because ordinary Alien carries its own collector, an app can have at most one large-runtime language (`app.aln` cannot be combined with `app.kt` in the same app).

`app.aln` changes only with a new release of the app. If a function has to change in an [update over the air](../../@main/toolchain/guides/app.md#opt-a-build-into-signed-updates), write that function in `app.ts`.

## Write a function

In this example, one resource lists trips, a second one summarizes them over a zero-copy table, and a button adds a trip.

Create `app.json`, `app.contract`, and `app.aln` in a new folder called `trips`.

```json app.json
{
  "name": "Trips",
  "app": { "id": "com.example.trips", "name": "Trips" }
}
```

```contract app.contract
type Trip = {
  name: string,
  km: number,
  minutes: number,
}

type Summary = {
  count: number,
  km: number,
  fastest: string,
}

type Saved = {
  name: string,
}

component App:
  state least = 0
  state draft = ""
  resource trips = trips() as shape Trip[] else empty()
  resource summary = summarize(trips, least) as shape Summary
  mutation saved as shape Saved refreshes trips
  derive saveCode = match failure(saved) { case some(f) => f.code, case none => "" }
  action edit(v: string):
    draft = v
  action save:
    send saved = addTrip(draft, 12)
  action onlyLong:
    least = 10
  view:
    column gap=8 padding=16:
      text `Trips: ${summary.count}, ${summary.km} km, fastest: ${summary.fastest}` testId="summary"
      button "Only long trips" press=onlyLong testId="long"
      input value=draft input=edit aria-label="Name" placeholder="Name" testId="draft"
      button "Add 12 km" press=save testId="save"
      if saveCode != "":
        text `Not saved: ${saveCode}` role="status" testId="save-code"
```

```lisp app.aln
(import exact_app)
(import exact_types)

(def exact-sources () -> str "trips, summarize, addTrip")

(def- push-added ((b TripBuilder) (xs (list Trip))) -> bool !ffi
  (if (null xs)
    t
    (if (Trip-builder-push b (car xs))
      (push-added b (cdr xs))
      nil)))

(def trips () -> Task (!ffi !dyn)
  (task-do
    (added <- (state-get))
    (let b (Trip-builder-new))
    (if (and (Trip-builder-push b (make-Trip "Harbor" 4.0 14.0))
             (Trip-builder-push b (make-Trip "Forest" 18.0 52.0))
             (push-added b (reverse added)))
      (let ((tbl (Trip-builder-finish b)))
        (if (null tbl)
          (task-fail "E_TABLE" "build failed")
          (task-ok tbl)))
      (task-fail "E_TABLE" "push failed"))))

(def- summarize-loop ((r TripRows) (least f64) (i i64) (n i64)
                      (cnt f64) (km f64) (best f64) (fastest str)) -> Summary !ffi
  (if (>= i n)
    (make-Summary cnt km fastest)
    (let ((d (Trip-rows-km r i)))
      (if (f64>= d least)
        (let ((speed (f64/ d (Trip-rows-minutes r i))))
          (if (f64> speed best)
            (summarize-loop r least (+ i 1) n (f64+ cnt 1.0) (f64+ km d) speed (Trip-rows-name r i))
            (summarize-loop r least (+ i 1) n (f64+ cnt 1.0) (f64+ km d) best fastest)))
        (summarize-loop r least (+ i 1) n cnt km best fastest)))))

(def summarize ((table TripTable) (least f64)) -> Task !ffi
  (let ((r (Trip-table-open table)))
    (task-ok (summarize-loop r least 0 (Trip-rows-len r) 0.0 0.0 0.0 "none"))))

(def add-trip ((name str) (km f64)) -> Task
  (let ((clean (str-trim name)))
    (if (= (len clean) 0)
      (task-fail "E_EMPTY" "A name is required")
      (task-do
        (added <- (state-get))
        (state-set (cons (make-Trip clean km 30.0) added))
        (task-ok (make-Saved clean))))))
```

You need Alien `0.1.1` on `PATH` or pointed to by `EXACT_ALIEN` (Exact checks the version and refuses mismatches without downloading a compiler), a C compiler for native hosts (web builds emit standalone plain WebAssembly directly from `alien`, needing neither `clang` nor `wasm-ld`), and a clone of the Exact repository. After [building the CLI](start.md), run:

```sh
EXACT_ALIEN=/path/to/alien target/debug/exact dev macos ../trips
```

The window shows **Trips: 2, 22 km, fastest: Forest**. Select **Only long trips** to see **Trips: 1, 18 km**. Select **Add 12 km** with an empty field to see **Not saved: E_EMPTY**. When you save an edit of `app.aln`, the app restarts with the new code on the same screen.

Add `app.test.contract` and run `target/debug/exact test ../trips` or `target/debug/exact test web ../trips`:

```contract-test app.test.contract
test "Adds a trip and refuses an empty name":
  expect text "summary" == "Trips: 2, 22 km, fastest: Forest"
  tap "save"
  expect text "save-code" == "Not saved: E_EMPTY"
  type "draft" "Coast"
  tap "save"
  expect text "summary" == "Trips: 3, 34 km, fastest: Coast"
```

- `exact_app` provides the cooperative `Task` surface (`task-ok`, `task-fail`, `task-do`, `task-join`, `task-join-all`, `task-race`, `task-spawn`, `task-on-drop`), per-session state (`state-get`, `state-set`), HTTP, streaming, file uploads/downloads, background transfers, WebSockets, timers, clock, life, secrets, files, and background task operations.
- `exact_types` holds the records, string enums, tagged enums, nominal zero-copy IBSL v1 tables (`<Record>Rows`, `<Record>Table`, `<Record>Builder`), and strict RFC 8259 / 6901 JSON codecs generated from `app.contract`.
- `(def exact-sources () -> str "trips, summarize, addTrip")` starts in column 1 and names each source as Contract spells it. Handler functions use kebab-case (`add-trip`) or the exact Contract name (`addTrip`).
- `exact check` compiles `app.aln` against the generated `exact_types` and `exact_entry` modules.

## Match the types

| Contract | Alien |
| --- | --- |
| `string` | `str` |
| `number` | `f64` |
| `bool` | `bool` (`t` / `nil`) |
| `unit` | `any` (`nil`) |
| `T?` | `(Opt T)` (`(None)` / `(Some v)`) |
| `type Trip = { .. }` | `(struct Trip ...)` in `exact_types` (`make-Trip`, `Trip-name`, `Trip-with-name`) |
| `enum Size = Small \| Large` | `(data Size (Size-Small) (Size-Large))` |
| `enum Draft = Clean \| Editing(text: string)` | `(data Draft (Draft-Clean) (Draft-Editing (text str)))` |
| `T[]` (flat record) | `<Record>Table` (zero-copy IBSL v1; open with `<Record>-table-open` to `<Record>Rows`) |
| `T[]` (other element) | `(list T)` |

### Tables and ownership

- `<Record>Table` parameters passed into a source are borrowed for the call (zero copy on native hosts). Passing one straight back to `(task-ok table)` returns Exact's handle with zero copy.
- To hold a table across turns in session state, await `(<Record>-table-keep table)` and release it with `(<Record>-table-release-task table)` when replaced or no longer needed.
- `(<Record>-builder-new)`, `(<Record>-builder-push b row)`, and `(<Record>-builder-finish b)` allocate outside Alien's GC heap on native hosts (unbounded up to IBSL v1's 4 GiB offsets; capped at 16 MiB on the web) and hand off by atomic reference count (`drop_view`). Returning a freshly built table transfers ownership to Exact; call `(<Record>-table-retain tbl)` if you keep a reference in state as well.

## Keep values between calls

Alien `--lib` modules forbid mutable globals. Define an optional `(def app-init () -> T ...)` for your initial session value, and read or replace it inside any `Task` with `(state-get)` and `(state-set next)`. Exact keeps one isolated state per open session and reclaims it on sign-out or close.

## Waiting, HTTP, services, and sockets

All waiting is single-threaded cooperative continuation passing inside `Task` (zero extra OS threads). `task-do` sequences steps, `task-join-all` launches concurrent fan-outs in one turn while preserving order, `task-race` settles with the first branch, and `task-spawn` launches session-owned background work:

```lisp
(def load-profile () -> Task
  (task-do
    (rep <- (http-send-ok (http-get "https://api.example.test/profile")))
    (match (Profile-from-json (HttpReply-body rep))
      ((Ok profile) (task-ok profile))
      ((Err err) (task-fail (AppError-code err) (AppError-message err))))))
```

- List every origin under `grants` in `app.json` (`net.fetch`, `net.websocket`, `secret.keep`, `background.sync`).
- Streaming HTTP (`http-open`, `http-open-stream`, `http-next-chunk`, `http-send-chunk`, `http-save-file`), background transfers (`transfer-download`, `transfer-status`, `transfer-cancel`, `transfer-wait`), WebSockets (`ws-connect`, `ws-send-text`, `ws-recv`, `ws-close`), timers (`sleep`, `clock-now`), app life (`life-state`, `life-begin-task`, `life-end-task`), secrets and hardware P-256 keys (`secret-read`, `secret-write`, `secret-call`), private files (`file-private-read`, `file-private-write`, `file-private-list`, `file-private-remove`), and background tasks (`bg-availability`, `bg-register`, `bg-unregister`) are all `Task` values.
- On native hosts, `app.aln` can also call POSIX `socket`/`bind`/`connect`/`send`/`recv` directly through `(extern-c ...)`.
- `<Record>-from-json`, `<Record>-to-json`, `<Record>-list-from-json`, and `<Record>-list-to-json` enforce strict RFC 8259 JSON with Contract defaults, duplicate-key refusal, finite numbers, and RFC 6901 pointer paths under `E_JSON`.

## Runtime traps

An uncaught `(error ...)` or runtime trap in Alien ends only the library on native hosts (returned as `-1` through Alien's `:on-error` trampoline and `alien_last_error()`) and traps and restarts the WebAssembly instance on the web, without bringing down the host process.

## Sibling files, libraries, and flags

Put sibling `.aln` modules beside `app.aln` and `(import helper)` directly. Configure additional `.aln` or `.c` files, include directories, archives, frameworks, system libraries, named module search directories, and Alien compiler flags under `"code.alien"` in `app.json`.

## Call Alien from TypeScript

Export synchronous direct functions with `(def exact-direct () -> str "total")`. They accept `f64`, `bool`, `str`, `<Record>Rows` (borrowed), and `<Record>Table` (owned), and return `f64`, `bool`, `<Record>Table`, a flat numeric/bool record, or `(Result <T> i64)`:

```lisp app.aln
(import exact_app)
(import exact_types)

(def exact-direct () -> str "total")

(def- total-loop ((r OrderRows) (least f64) (i i64) (n i64) (cnt f64) (amt f64)) -> Total !ffi
  (if (>= i n)
    (make-Total cnt amt)
    (let ((p (Order-rows-price r i)))
      (if (f64>= p least)
        (total-loop r least (+ i 1) n (f64+ cnt 1.0) (f64+ amt (f64* p (Order-rows-quantity r i))))
        (total-loop r least (+ i 1) n cnt amt)))))

(def total ((orders OrderRows) (least f64)) -> Total !ffi
  (total-loop orders least 0 (Order-rows-len orders) 0.0 0.0))
```

Returning `(Err code)` or trapping in a direct function throws a JavaScript error in `app.ts`.

## Where it runs

| Host | `app.aln` |
| --- | --- |
| macOS, iOS, Linux, web (`wasm32-unknown-unknown`) | Yes |
| Android (`arm64-v8a`, `x86_64`) | Yes (`armeabi-v7a` refused: Alien 0.1.1 has no 32-bit ARM Android target) |
| `exact test`, `exact test web` | Yes |
| watchOS | Dated gap (2026-12-31): Alien 0.1.1 has no watchOS target |
| Windows | Dated gap (2026-12-31): Alien 0.1.1 publishes no Windows host compiler binary |
