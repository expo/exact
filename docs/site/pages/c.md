# Write app logic in C

An app's `app.c` holds C11 functions that Contract calls by name, as it calls the functions of [`app.ts`](typescript.md) and [`app.rs`](rust.md). Exact compiles the file to machine code on a Mac, an iPhone and Android, and to freestanding WebAssembly on the web. An app with `app.c` and no `app.ts` contains no JavaScript engine.

Use it when you want C11's speed, small binaries or existing C libraries. An app can combine `app.c` with `app.ts` or other compiled languages (`app.rs`, `app.cpp`, `app.zig`, `app.lsr`, `app.blood`), with each source and direct function owned by one file.

`app.c` changes only with a new release of the app. If a function has to change in an [update over the air](../../@main/toolchain/guides/app.md#opt-a-build-into-signed-updates), write that function in `app.ts`.

## Write a function

In this example, one resource lists trips, a second one summarizes them in place from a table, and a button adds a trip.

Create `app.json`, `app.contract` and `app.c` in a new folder called `trips`.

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

```c app.c
#include "exact_types.h"

typedef struct {
    Trip *added;
    size_t count;
    size_t cap;
} App;

static void app_close(App *app) {
    for (size_t i = 0; i < app->count; i++) exact_str_free(&app->added[i].name);
    free(app->added);
}

static void trips(App *app, exact_call *call) {
    size_t total = 2u + app->count;
    Trip *items = (Trip *)malloc(total * sizeof(Trip));
    items[0] = (Trip){ .name = exact_str_lit("Harbor"), .km = 4.0, .minutes = 14.0 };
    items[1] = (Trip){ .name = exact_str_lit("Forest"), .km = 18.0, .minutes = 52.0 };
    for (size_t i = 0; i < app->count; i++) items[2u + i] = app->added[i];
    exact_answer_trips(call, (TripList){ items, total });
    free(items);
}

static void summarize(App *app, exact_call *call, TripTable trips, double least) {
    (void)app;
    TripRows rows;
    if (!TripTable_open(trips, &rows)) {
        exact_fail(call, "E_TABLE", "invalid trips table");
        return;
    }
    Summary s = { .count = 0.0, .km = 0.0, .fastest = exact_str_lit("none") };
    double best = 0.0;
    for (size_t i = 0; i < TripRows_len(rows); i++) {
        TripRow r = TripRows_get(rows, i);
        double km = TripRow_km(r);
        if (km < least) continue;
        s.count += 1.0;
        s.km += km;
        double speed = km / TripRow_minutes(r);
        if (speed > best) {
            best = speed;
            s.fastest = TripRow_name(r);
        }
    }
    exact_answer_summarize(call, s);
}

static void addTrip(App *app, exact_call *call, exact_str raw_name, double km) {
    exact_str name = exact_str_trim(raw_name);
    if (name.len == 0) {
        exact_fail(call, "E_EMPTY", "A name is required");
        return;
    }
    if (app->count == app->cap) {
        size_t next = app->cap ? app->cap * 2u : 4u;
        app->added = (Trip *)realloc(app->added, next * sizeof(Trip));
        app->cap = next;
    }
    app->added[app->count++] = (Trip){
        .name = exact_str_dup(name),
        .km = km,
        .minutes = 30.0,
    };
    exact_answer_addTrip(call, (Saved){ .name = name });
}

EXACT_EXPORT_APP(App, NULL, app_close, trips, summarize, addTrip);
```

You need a C11 compiler (`clang` via Xcode Command Line Tools, LLVM, or the Android NDK for Android). Test the app with `exact test ../trips` or in Chrome with `exact test web ../trips`:

```contract-test app.test.contract
test "Adds a trip and refuses an empty name":
  expect text "summary" == "Trips: 2, 22 km, fastest: Forest"
  tap "save"
  expect text "save-code" == "Not saved: E_EMPTY"
  type "draft" "Coast"
  tap "save"
  expect text "summary" == "Trips: 3, 34 km, fastest: Coast"
```

- `exact_types.h` is generated from `app.contract` when Exact checks or builds `app.c`. It declares structs, enums, JSON encoders/decoders, table readers/builders, and typed `exact_answer_<source>` functions.
- `EXACT_EXPORT(App, ...)` (or `EXACT_EXPORT_APP(App, open_fn, close_fn, ...)`) starts in column 1, once in the file, and checks every function's parameter types at compile time.
- `exact check` runs `clang -fsyntax-only` against `exact_types.h`, catching type mismatches before linking.

## Match the types

| Contract | C (`exact_types.h`) |
| --- | --- |
| `string` | `exact_str` (`{ const char *data; size_t len; }`) |
| `number` | `double` |
| `bool` | `bool` |
| `unit` | `exact_unit` (omitted in `exact_answer_<source>(call)`) |
| `T?` | `exact_f64_opt`, `exact_bool_opt`, `exact_str_opt`, `<Name>Opt` |
| `type Trip = { .. }` | `typedef struct Trip { .. } Trip;` |
| `enum Sort = *"a" \| "b"` | `typedef enum { Sort_A, Sort_B } Sort;` |
| `enum Draft = Clean \| Editing(text: string)` | `DraftTag` + `struct Draft { DraftTag tag; union { .. } as; }` |
| `T[]` as a result | `<Name>List` (`{ T *items; size_t len; }`) |
| `T[]` as a parameter | `<Name>Table` for flat records, otherwise `<Name>List` |

- `<Name>Table_open(table, &rows)` opens a flat-record table in place with zero copies. Call `<Name>Table_keep(call, table, on_kept, on_drop, ctx)` to keep a table across HTTP replies, and `exact_kept_release(kept)` when done.
- `<Name>Builder_init(&b, cap)`, `<Name>Builder_push(&b, &row)` and `<Name>Builder_finish(&b, &buf)` build an IBSL v1 table buffer from C.

## Send requests and parse JSON

List allowed origins under `grants` in `app.json`. Start a request with `exact_http_get`, `exact_http_post`, `exact_http_put`, `exact_http_patch`, `exact_http_delete` or `exact_http_request`, then call `exact_http_send(call, &req, on_reply, ctx)`:

```c
static void on_notes(exact_call *call, const exact_http_reply *reply, void *ud) {
    (void)ud;
    if (!reply->ok) {
        exact_fail_str(call, exact_str_lit("E_NETWORK"), reply->error);
        return;
    }
    NoteList notes;
    exact_json_err err;
    if (!NoteList_from_reply(reply, &notes, &err)) {
        exact_fail(call, "E_JSON", err.message);
        return;
    }
    exact_answer_notes(call, notes);
    NoteList_free(&notes);
}

static void notes(App *app, exact_call *call) {
    (void)app;
    exact_http_req req = exact_http_get("http://127.0.0.1:4801/notes");
    exact_http_send(call, &req, on_notes, NULL);
}
```

- Start multiple requests from the same call to run them concurrently; register cleanup with `exact_call_on_drop(call, free_fn, ctx)` or `exact_http_send_with_drop`.
- Use `exact_http_spawn(exact_call_runtime(call), &req, on_reply, on_drop, ctx)` for session work that outlives one call and ends on sign-out or close.
- `<Type>_from_json` and `<Type>_from_reply` enforce strict RFC 8259 JSON, apply Contract field defaults, and report errors with RFC 6901 paths such as `at /items/1/title`.

## Call C from TypeScript

Export synchronous functions with `EXACT_EXPORT_DIRECT(...)`. They accept `<Record>Rows`, `double`, `bool`, and `exact_str`, and return `double`, `bool`, or a flat record of numbers and booleans (or `int32_t` with a trailing `T *out` parameter to report failure):

```c app.c
#include "exact_types.h"

static Total total(OrderRows orders, double least) {
    Total t = { .amount = 0.0, .orders = 0.0 };
    for (size_t i = 0; i < OrderRows_len(orders); i++) {
        OrderRow o = OrderRows_get(orders, i);
        if (OrderRow_price(o) >= least) {
            t.amount += OrderRow_price(o) * OrderRow_quantity(o);
            t.orders += 1.0;
        }
    }
    return t;
}

EXACT_EXPORT_DIRECT(total);
```

A single `app.c` can declare both `EXACT_EXPORT(App, ...)` and `EXACT_EXPORT_DIRECT(...)`.

## Sibling files, headers, libraries, and flags

Name extra C sources, include directories, static archives, frameworks, system libraries, or compiler flags under `"code.c"` in `app.json` (with optional `"macos"`, `"ios"`, `"android"`, and `"web"` overrides):

```json app.json
{
  "app": { "id": "com.example.trips", "name": "Trips" },
  "code": {
    "c": {
      "sources": ["math_helpers.c"],
      "includes": ["include"],
      "flags": ["-Wall"],
      "macos": { "libraries": ["Accelerate.framework"] },
      "android": { "libraries": ["m"] }
    }
  }
}
```

## Where it runs

| Host | `app.c` |
| --- | --- |
| Mac, iPhone, Android, web | Yes |
| Linux, Windows | Not yet |
| `exact test`, `exact test web` | Yes |
