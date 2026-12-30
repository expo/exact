//! Guide examples and multi-language integration tests for additional compiled app-code
//! languages (`app.zig`, `app.lsr`, `app.blood`) across hostless `exact test` and `exact test web`
//! (LLP 1279 D1, D4, D6).

use std::fs;
use std::path::Path;

fn exact(args: &[&str], cwd: &Path) -> exact_op::Envelope {
    let owned: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    exact_cli::run(&owned, cwd)
}

fn assert_all_tests_passed(env: &exact_op::Envelope, label: &str) {
    assert_eq!(
        env.exit_code,
        0,
        "{label}: expected exit 0, got {}:\n{}",
        env.exit_code,
        serde_json::to_string_pretty(env).unwrap_or_default()
    );
    let tests = env.result["tests"]
        .as_array()
        .unwrap_or_else(|| panic!("{label}: missing result.tests: {}", env.result));
    assert!(!tests.is_empty(), "{label}: ran 0 tests");
    for row in tests {
        assert!(
            row.get("unknown").is_none(),
            "{label}: test {} was unknown: {row}",
            row["name"]
        );
        let failed = row["failures"].as_array().map_or(0, Vec::len);
        assert_eq!(failed, 0, "{label}: test {} failed: {row}", row["name"]);
    }
}

const TRIPS_CONTRACT: &str = r#"type Trip = {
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
"#;

const TRIPS_TEST: &str = r#"test "Adds a trip and refuses an empty name":
  expect text "summary" == "Trips: 2, 22 km, fastest: Forest"
  tap "save"
  expect text "save-code" == "Not saved: E_EMPTY"
  type "draft" "Coast"
  tap "save"
  expect text "summary" == "Trips: 3, 34 km, fastest: Coast"
"#;

#[test]
#[ignore = "compiles Zig and Rust for hostless and web exact test; scheduled by app-library-suite"]
fn zig_guide_example_and_mixed_rust_zig_ts_pass_hostless_and_web() {
    // 1. Checked example from `docs/site/pages/zig.md` (Trips app with IBSL Table<Trip>).
    let guide = tempfile::tempdir().unwrap();
    fs::write(
        guide.path().join("app.json"),
        r#"{"name":"Trips","app":{"id":"com.example.trips.zig","name":"Trips"}}"#,
    )
    .unwrap();
    fs::write(guide.path().join("app.contract"), TRIPS_CONTRACT).unwrap();
    fs::write(
        guide.path().join("app.zig"),
        r#"const std = @import("std");
const exact = @import("exact_app");
const types = @import("exact_types");

pub const exact_sources = .{ "trips", "summarize", "addTrip" };

pub const App = struct {
    added: std.ArrayList(types.Trip) = .empty,

    pub fn deinit(self: *App, alloc: std.mem.Allocator) void {
        for (self.added.items) |t| alloc.free(t.name);
        self.added.deinit(alloc);
    }

    pub fn trips(self: *App, call: *exact.Call) void {
        const arena = call.turnAllocator();
        var list: std.ArrayList(types.Trip) = .empty;
        list.append(arena, .{ .name = "Harbor", .km = 4.0, .minutes = 14.0 }) catch return;
        list.append(arena, .{ .name = "Forest", .km = 18.0, .minutes = 52.0 }) catch return;
        for (self.added.items) |t| list.append(arena, t) catch return;
        call.answer(list.items);
    }

    pub fn summarize(_: *App, call: *exact.Call, table: exact.Table(types.Trip), least: f64) void {
        const rows = table.open() catch {
            call.fail("E_TABLE", "invalid table");
            return;
        };
        var out = types.Summary{ .count = 0.0, .km = 0.0, .fastest = "none" };
        var best: f64 = 0.0;
        for (0..rows.len()) |i| {
            const trip = rows.get(i);
            if (trip.km() < least) continue;
            out.count += 1.0;
            out.km += trip.km();
            const speed = trip.km() / trip.minutes();
            if (speed > best) {
                best = speed;
                out.fastest = trip.name();
            }
        }
        call.answer(out);
    }

    pub fn addTrip(self: *App, call: *exact.Call, name: []const u8, km: f64) void {
        const clean = std.mem.trim(u8, name, " \t\r\n");
        if (clean.len == 0) {
            call.fail("E_EMPTY", "A name is required");
            return;
        }
        const owned = exact.allocator.dupe(u8, clean) catch {
            call.fail("E_OOM", "out of memory");
            return;
        };
        self.added.append(exact.allocator, .{ .name = owned, .km = km, .minutes = 30.0 }) catch {
            exact.allocator.free(owned);
            call.fail("E_OOM", "out of memory");
            return;
        };
        call.answer(types.Saved{ .name = owned });
    }
};
"#,
    )
    .unwrap();
    fs::write(guide.path().join("app.test.contract"), TRIPS_TEST).unwrap();

    let guide_hostless = exact(&["test"], guide.path());
    assert_all_tests_passed(&guide_hostless, "Zig guide example hostless");
    let guide_web = exact(&["test", "web"], guide.path());
    assert_all_tests_passed(&guide_web, "Zig guide example web");

    // 2. Mixed app.rs + app.zig + app.ts with disjoint sources and shared table direct calls.
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.mixed.zig","name":"MixedZig"}}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.contract"),
        r#"type Order = { price: number, quantity: number }
type Total = { amount: number, orders: number }

component App:
  resource r = fromRust() as shape string
  resource z = fromZig() as shape string
  resource s = combined(10) as shape string
  view:
    column:
      text r testId="rust"
      text z testId="zig"
      text s testId="summary"
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.rs"),
        r#"use exact_app::{Error, Rows};
use exact_types::Order;

#[derive(Default)]
struct RustPart;
exact_app::export!(RustPart: fromRust; rustCount);
impl RustPart {
    async fn from_rust(&self) -> Result<String, Error> { Ok("rust-ok".into()) }
}
fn rustCount(orders: Rows<'_, Order>) -> f64 { orders.len() as f64 }
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.zig"),
        r#"const exact = @import("exact_app");
const types = @import("exact_types");

pub const exact_sources = .{"fromZig"};
pub const exact_direct = .{"zigTotal"};

pub const App = struct {
    pub fn fromZig(_: *App, call: *exact.Call) void {
        call.answer("zig-ok");
    }
};

pub fn zigTotal(orders: exact.Rows(types.Order), least: f64) types.Total {
    var t = types.Total{ .amount = 0.0, .orders = 0.0 };
    for (0..orders.len()) |i| {
        const o = orders.get(i);
        if (o.price() >= least) {
            t.amount += o.price() * o.quantity();
            t.orders += 1.0;
        }
    }
    return t;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.ts"),
        r#"import { rustCount, zigTotal } from "exact:app";
import { table } from "exact:table";

const orders = table.Order([
  { price: 4, quantity: 10 },
  { price: 12.5, quantity: 2 },
  { price: 30, quantity: 1 },
]);

export function combined(least: number): string {
  const n = rustCount(orders);
  const t = zigTotal(orders, least);
  return `${n}:${t.orders}:${t.amount}`;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.test.contract"),
        r#"test "mixed Rust + Zig + TS sources and shared table direct calls":
  expect text "rust" == "rust-ok"
  expect text "zig" == "zig-ok"
  expect text "summary" == "3:2:55"
"#,
    )
    .unwrap();

    let hostless = exact(&["test"], dir.path());
    assert_all_tests_passed(&hostless, "mixed Rust+Zig+TS hostless");
    let web = exact(&["test", "web"], dir.path());
    assert_all_tests_passed(&web, "mixed Rust+Zig+TS web");
}
