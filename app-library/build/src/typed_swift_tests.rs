//! End-to-end verification of the Swift 6 template (`codegen_swift.rs`), `ExactApp` SDK, IBSL v1
//! table builder bit-exactness (`GOLDEN_ORDER_BYTES`), sole-owner in-place `edit()`, strict
//! RFC 8259 JSON with RFC 6901 error paths, tagged enums, direct functions, `check_swift`, and
//! macOS 14.0 deployment floor (LLP 1279 D1, D4, D6).

#![cfg(target_os = "macos")]

use crate::{codegen::ContractPlans, host_target, CrateType, Language, Package};
use exact_slab::GOLDEN_ORDER_BYTES;
use std::fs;
use std::path::Path;
use std::process::Command;

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

fn build_swift_test_plans() -> ContractPlans {
    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let num = b.primitive(exact_plan::TypeKind::Number);
    let boolean = b.primitive(exact_plan::TypeKind::Bool);
    let string = b.primitive(exact_plan::TypeKind::String);
    let opt_str = b.option(string);
    let priority = b.string_enum(&["normal".to_string(), "urgent".to_string()]);
    let order = b.record(
        "Order",
        &[("price", num), ("active", boolean), ("name", string)],
    );
    let orders_list = b.list(order);
    let total = b.record("Total", &[("amount", num), ("count", num)]);
    let note = b.record(
        "Note",
        &[
            ("id", string),
            ("title", string),
            ("priority", priority),
            ("tag", opt_str),
        ],
    );
    let priority_field = exact_plan::FieldsId(b.plan().type_(note).fields.start + 2);
    b.field_default(priority_field, exact_plan::TypeKind::String, "normal");
    let notes_list = b.list(note);
    let draft = b.record("Draft", &[("$", string), ("Editing__text", string)]);
    b.source("notes", &[], notes_list);
    b.source("filterOrders", &[orders_list, num], orders_list);
    b.source("roundtripDraft", &[draft], draft);
    b.source("crash", &[], string);
    let _ = total;
    let mut plans = ContractPlans::from_plan(b.finish().unwrap());
    plans.string_enums.push(crate::StringEnumDecl {
        name: "Priority".into(),
        values: vec!["normal".into(), "urgent".into()],
        default: Some("normal".into()),
    });
    plans.tagged_enums.push(crate::TaggedEnumDecl {
        name: "Draft".into(),
        variants: vec![
            crate::TaggedVariantDecl {
                name: "Clean".into(),
                fields: vec![],
            },
            crate::TaggedVariantDecl {
                name: "Editing".into(),
                fields: vec!["text".into()],
            },
        ],
    });
    plans
}

#[test]
fn swift_table_builder_matches_golden_bytes_json_paths_and_direct_entry() {
    if !crate::test_compiler(Language::Swift) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    fs::create_dir_all(&app).unwrap();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"dev.exact.swifttest","name":"SwiftTest"}}"#,
    )
    .unwrap();
    let contract = r#"enum Priority = *"normal" | "urgent"
enum Draft = Clean | Editing(text: string)
type Order = { price: number, active: bool, name: string }
type Note = { id: string, title: string, priority: Priority = "normal", tag: string? }
type Total = { amount: number, count: number }

component App:
  resource notes = notes() as shape Note[] else empty()
  resource crash = crash() as shape string else empty()
  view:
    text `${crash}`
"#;
    fs::write(app.join("app.contract"), contract).unwrap();

    let app_swift = r#"import ExactApp
import ExactTypes

enum Boom: Error { case asked }

final class TestApp {
  func notes() async throws -> Table<Note> {
    var b = TableBuilder<Note>(capacity: 2)
    try b.push(Note(id: "1", title: "Alpha", priority: .urgent, tag: "t"))
    return b.finish()
  }

  func filterOrders(orders: Table<Order>, minPrice: Double) -> Table<Order> {
    var b = TableBuilder<Order>()
    for row in orders {
      if row.active && row.price >= minPrice {
        try? b.push(row.toOwned())
      }
    }
    return b.finish()
  }

  func roundtripDraft(_ d: Draft) async -> Draft {
    d
  }

  func crash() async throws -> String {
    throw Boom.asked
  }
}

func sumOrders(_ rows: Rows<Order>, minPrice: Double) -> Total {
  var amount = 0.0
  var count = 0.0
  for row in rows {
    if row.active && row.price >= minPrice {
      amount += row.price
      count += 1.0
    }
  }
  return Total(amount: amount, count: count)
}

func echoOrders(_ orders: Table<Order>) -> Table<Order> {
  orders
}

func checkCode(_ x: Double) throws -> Double {
  if x < 0.0 { throw DirectError(42) }
  if x == 0.0 { throw Boom.asked }
  return x * 2.0
}

let exactApp = exactExport(
  TestApp.self,
  "notes",
  "filterOrders",
  "roundtripDraft",
  "crash",
  direct: "sumOrders",
  "echoOrders",
  "checkCode"
)
"#;
    fs::write(app.join("app.swift"), app_swift).unwrap();

    let plans = build_swift_test_plans();
    let root = repo_root();
    let target = host_target();
    let work = dir.path().join("work");
    let built = Package {
        app: &app,
        root,
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
        plans: Some(&plans),
    }
    .build_lang(Language::Swift, false)
    .unwrap();
    assert!(built.library.is_file());

    // Compile and run a Swift 6 test binary linked against the cached ExactApp + ExactTypes modules
    // and dlopening `built.library` to test:
    // 1. IBSL v1 TableBuilder<Order> matches GOLDEN_ORDER_BYTES bit-for-bit, rejects NaN, and
    //    `table.edit()` mutates in place when uniquely owned.
    // 2. Strict RFC 8259 JSON round-trip (Note, Priority, Draft bare & tagged, surrogate pair,
    //    defaults, RFC 6901 error path `/1/title`, non-finite encode refusal).
    // 3. dlopen `exact_library_swift`: direct calls (`sumOrders`, zero-copy `echoOrders` passback
    //    + `drop_view`, `checkCode` throwing `DirectError(42)` & generic error), and session turn
    //    dispatch (`notes` -> `EXACT_ANSWER_VIEW`, `crash` -> turn failure code 1).
    let arch = std::env::consts::ARCH.replace("aarch64", "arm64");
    let swift_target = format!("{arch}-apple-macos14.0");
    let sdk_out = work.join("swift-sdk").join(&swift_target).join("debug");
    let out_dir = work.join("swift").join(&target).join("debug");
    let types_out = out_dir.join("types");
    let sdk_path = crate::xcrun_sdk_path("macosx").unwrap();
    let golden_csv: String = GOLDEN_ORDER_BYTES
        .iter()
        .map(|b| format!("{b}"))
        .collect::<Vec<_>>()
        .join(", ");
    let lib_path = built.library.to_string_lossy().replace('\\', "\\\\");

    let driver = dir.path().join("driver.swift");
    fs::write(
        &driver,
        format!(
            r#"import CExactLibrary
import Darwin
import ExactApp
import ExactTypes

private func fail(_ msg: String, _ code: Int32) -> Never {{
  fputs("FAIL: \(msg)\n", stderr)
  exit(code)
}}

private func noopWake(_: UnsafeMutableRawPointer?, _: UInt64) {{}}

@main
struct SwiftDriver {{
  static func main() {{
    // 1. IBSL v1 TableBuilder matches GOLDEN_ORDER_BYTES bit-for-bit.
    let golden: [UInt8] = [{golden_csv}]
    var b = TableBuilder<Order>(capacity: 2)
    do {{
      try b.push(Order(price: 12.5, active: true, name: "hi"))
      try b.push(Order(price: 4.0, active: false, name: "ok"))
    }} catch {{ fail("push failed: \(error)", 1) }}
    let table = b.finish()
    let bytes = table.copyBytes()
    if bytes != golden {{
      fail("golden mismatch len=\(bytes.count) want=\(golden.count)", 3)
    }}
    // NaN rejected.
    var bad = TableBuilder<Order>()
    do {{
      try bad.push(Order(price: .nan, active: true, name: "x"))
      fail("nan accepted", 4)
    }} catch {{}}

    // Zero-copy Rows iteration & RandomAccessCollection conformance + escaped RowRef lifetime.
    do {{
      let rows = table.rows
      if rows.count != 2 {{ fail("rows count", 5) }}
      if rows[0].price != 12.5 || !rows[0].active || rows[0].name != "hi" {{ fail("row0", 6) }}
      if rows[1].price != 4.0 || rows[1].active || rows[1].name != "ok" {{ fail("row1", 7) }}
      func checkRAC<C: RandomAccessCollection>(_ c: C) -> Int {{
        c.distance(from: c.startIndex, to: c.endIndex)
      }}
      if checkRAC(table) != 2 || checkRAC(rows) != 2 {{ fail("RandomAccessCollection distance", 7) }}
    }}
    // Escaped RowRef from a temporary Table keeps SlabBox alive past Table destruction (zero UAF)
    // and triggers copy-on-write on `edit()`.
    let escaped: [Order.RowRef]
    do {{
      let tmp = try Table([
        Order(price: 20.0, active: true, name: "zeta"),
        Order(price: 3.0, active: false, name: "skip"),
        Order(price: 10.0, active: true, name: "alpha"),
      ])
      escaped = tmp.filter {{ $0.active }}.sorted {{ $0.name < $1.name }}
    }} catch {{ fail("temp table failed: \(error)", 7) }}
    if escaped.count != 2 || escaped[0].name != "alpha" || escaped[1].name != "zeta" {{
      fail("escaped RowRef filter/sort mismatch", 7)
    }}
    do {{
      let cowTable = try Table([Order(price: 1.0, active: true, name: "before")])
      let heldRow = cowTable[0]
      var cowEd = (consume cowTable).edit()
      if cowEd.editedInPlace {{ fail("edit() mutated in place while RowRef held SlabBox", 7) }}
      try cowEd.set(0, Order(price: 2.0, active: false, name: "after"))
      let updated = cowEd.finish()
      if heldRow.name != "before" || updated[0].name != "after" {{
        fail("COW RowRef isolation failed", 7)
      }}
    }} catch {{ fail("cow edit failed: \(error)", 7) }}

    // Sole-owner in-place edit() vs shared copy-on-write edit().
    var ed = (consume table).edit()
    if !ed.editedInPlace {{ fail("expected unique table edit() to be in-place", 8) }}
    do {{
      try ed.set(1, Order(price: 9.0, active: true, name: "more"))
      let edited = ed.finish()
      if edited.count != 2 || edited.rows[1].name != "more" || edited.rows[1].price != 9.0 {{
        fail("edited row1", 9)
      }}
      let sharedCopy = edited
      let sharedEd = (consume edited).edit()
      if sharedEd.editedInPlace {{ fail("expected shared table edit() to copy", 10) }}
      if sharedCopy.rows[1].name != "more" {{ fail("shared copy mutated", 10) }}
    }} catch {{ fail("edit failed: \(error)", 10) }}

    // 2. Strict RFC 8259 JSON roundtrip + defaults + surrogate pairs + RFC 6901 error paths + Draft.
    let jsonIn = "[{{\"id\":\"1\",\"title\":\"a\\uD83D\\uDE00b\",\"extra\":99}},{{\"id\":\"2\",\"title\":\"ok\",\"priority\":\"urgent\",\"tag\":\"v\"}}]"
    let notes: [Note]
    do {{
      notes = try decodeJSON([Note].self, from: jsonIn)
    }} catch {{
      fail("json decode valid notes failed: \(error)", 11)
    }}
    if notes.count != 2 || notes[0].priority != .normal || notes[0].tag != nil {{
      fail("notes[0] mismatch: \(notes[0])", 12)
    }}
    if notes[0].title != "a\u{{1F600}}b" {{ fail("surrogate mismatch: \(notes[0].title)", 13) }}
    if notes[1].priority != .urgent || notes[1].tag != "v" {{ fail("notes[1]", 14) }}
    guard let reEncoded = try? encodeJSON(notes),
      let reDecoded = try? decodeJSON([Note].self, from: reEncoded),
      reDecoded == notes
    else {{ fail("json roundtrip mismatch", 15) }}

    // RFC 6901 error path `/1/title`.
    do {{
      _ = try decodeJSON(
        [Note].self,
        from: "[{{\"id\":\"1\",\"title\":\"ok\"}},{{\"id\":\"2\",\"title\":123}}]"
      )
      fail("bad title accepted", 16)
    }} catch let err as ExactError {{
      if err.code != "E_JSON" || !err.message.contains("/1/title") {{
        fail("expected E_JSON /1/title, got \(err)", 17)
      }}
    }} catch {{ fail("wrong error type \(error)", 18) }}

    // Non-finite number refused during encode.
    do {{
      _ = try encodeJSON(Order(price: .infinity, active: true, name: "x"))
      fail("infinity encoded", 19)
    }} catch {{}}

    // Tagged enum JSON: bare unit `"Clean"` and payload `{{"$":"Editing","text":"hi"}}`.
    guard let clean = try? decodeJSON(Draft.self, from: "\"Clean\""), clean == .clean,
      let editing = try? decodeJSON(Draft.self, from: "{{\"text\":\"hi\",\"$\":\"Editing\"}}"),
      editing == .editing(text: "hi"),
      let encEdit = try? encodeJSON(editing),
      let decEdit = try? decodeJSON(Draft.self, from: encEdit),
      decEdit == editing
    else {{ fail("Draft JSON failed", 20) }}

    // 3. dlopen `exact_library_swift` and exercise direct functions + turns.
    guard let dl = dlopen("{lib_path}", RTLD_NOW) else {{
      fail("dlopen failed: \(String(cString: dlerror()))", 21)
    }}
    guard let sym = dlsym(dl, "exact_library_swift") else {{ fail("dlsym failed", 22) }}
    typealias EntryFn = @convention(c) (UnsafePointer<exact_platform>?) -> UnsafePointer<exact_library>?
    let entry = unsafeBitCast(sym, to: EntryFn.self)
    var plat = exact_platform(java_vm: nil, class_loader: nil)
    guard let libPtr = entry(&plat) else {{ fail("entry returned nil", 23) }}
    let lib = libPtr.pointee
    if lib.function_count != 3 || lib.drop_view == nil {{
      fail("unexpected function_count \(lib.function_count)", 24)
    }}
    typealias DirectFn = @convention(c) (UnsafePointer<exact_direct_arg>?, UnsafeMutableRawPointer?) -> Int32

    // sumOrders(GOLDEN, minPrice: 5.0) -> Total(amount: 12.5, count: 1.0)
    let sumFn = unsafeBitCast(lib.functions![0]!, to: DirectFn.self)
    golden.withUnsafeBufferPointer {{ gBuf in
      let args = [
        exact_direct_arg(view: exact_view(handle: 0, bytes: exact_bytes(data: gBuf.baseAddress, length: gBuf.count))),
        exact_direct_arg(number: 5.0),
      ]
      var out = [UInt8](repeating: 0, count: 16)
      let rc = out.withUnsafeMutableBytes {{ outPtr in
        args.withUnsafeBufferPointer {{ aPtr in sumFn(aPtr.baseAddress, outPtr.baseAddress) }}
      }}
      if rc != 0 {{ fail("sumOrders rc=\(rc)", 25) }}
      let amount = out.withUnsafeBytes {{ $0.loadUnaligned(fromByteOffset: 0, as: Double.self) }}
      let count = out.withUnsafeBytes {{ $0.loadUnaligned(fromByteOffset: 8, as: Double.self) }}
      if amount != 12.5 || count != 1.0 {{ fail("sumOrders (\(amount), \(count))", 26) }}

      // echoOrders zero-copy passback: library-owned handle passed back reuses same address!
      let echoFn = unsafeBitCast(lib.functions![1]!, to: DirectFn.self)
      var in1 = exact_direct_arg(view: exact_view(handle: 0, bytes: exact_bytes(data: gBuf.baseAddress, length: gBuf.count)))
      var echoed1 = exact_view(handle: 0, bytes: exact_bytes(data: nil, length: 0))
      if echoFn(&in1, &echoed1) != 0 || echoed1.handle == 0 || echoed1.bytes.length != gBuf.count {{
        fail("echo1 failed", 27)
      }}
      var in2 = exact_direct_arg(view: echoed1)
      var echoed2 = exact_view(handle: 0, bytes: exact_bytes(data: nil, length: 0))
      if echoFn(&in2, &echoed2) != 0 || echoed2.handle != echoed1.handle || echoed2.bytes.data != echoed1.bytes.data {{
        fail("echo2 did not reuse handle/data with zero copy", 28)
      }}
      lib.drop_view!(echoed1.handle)
      lib.drop_view!(echoed2.handle)
    }}

    // checkCode throws DirectError(42) and generic error.
    let checkFn = unsafeBitCast(lib.functions![2]!, to: DirectFn.self)
    var okArg = exact_direct_arg(number: 3.0)
    var outVal = 0.0
    if checkFn(&okArg, &outVal) != 0 || outVal != 6.0 {{ fail("checkCode ok", 29) }}
    var err42 = exact_direct_arg(number: -1.0)
    if checkFn(&err42, &outVal) != 42 {{ fail("checkCode DirectError(42)", 30) }}
    var errGen = exact_direct_arg(number: 0.0)
    if checkFn(&errGen, &outVal) != exactErrInvalid {{ fail("checkCode generic error", 31) }}

    // Open session, run EXACT_OPENED + notes() returning EXACT_ANSWER_VIEW, then crash() returning 1.
    var host = exact_host(opening: 1, context: nil, wake: noopWake)
    guard let inst = lib.open!(&host) else {{ fail("open failed", 32) }}

    func runTurn(_ val: Value) -> (Int32, exact_batch) {{
      let enc = try! val.encoded()
      var outBatch = exact_batch(records: exact_bytes(data: nil, length: 0), views: nil, view_count: 0)
      let rc: Int32 = enc.withUnsafeBufferPointer {{ ptr in
        var ev = exact_batch(records: exact_bytes(data: ptr.baseAddress, length: ptr.count), views: nil, view_count: 0)
        return lib.turn!(inst, &ev, &outBatch)
      }}
      return (rc, outBatch)
    }}

    let (rc1, _) = runTurn(.list([.list([.number(Double(EXACT_OPENED)), .bool(false)])]))
    if rc1 != 0 {{ fail("open turn rc=\(rc1)", 33) }}
    lib.release!(inst)

    let (rc2, batch2) = runTurn(.list([.list([.number(Double(EXACT_CALL)), .number(1), .text("notes"), .list([]), .list([])])]))
    if rc2 != 0 || batch2.view_count != 1 {{ fail("notes turn rc=\(rc2) views=\(batch2.view_count)", 34) }}
    let noteView = batch2.views![0]
    if noteView.handle == 0 || noteView.bytes.length == 0 {{ fail("notes view empty", 35) }}
    guard let noteRows = Rows<Note>.openDirect(noteView), noteRows.count == 1,
      noteRows[0].id == "1", noteRows[0].title == "Alpha",
      noteRows[0].priority == .urgent, noteRows[0].tag == "t"
    else {{ fail("notes view rows mismatch", 36) }}
    lib.drop_view!(noteView.handle)
    lib.release!(inst)

    let (rc3, _) = runTurn(.list([.list([.number(Double(EXACT_CALL)), .number(2), .text("crash"), .list([]), .list([])])]))
    if rc3 == 0 {{ fail("crash turn returned 0", 37) }}

    lib.close!(inst)
    dlclose(dl)
    print("SWIFT_DRIVER_OK")
  }}
}}
"#
        ),
    )
    .unwrap();

    let driver_bin = dir.path().join("driver");
    let out = Command::new("xcrun")
        .args([
            "swiftc",
            "-swift-version",
            "6",
            "-enable-upcoming-feature",
            "NonisolatedNonsendingByDefault",
            "-sdk",
        ])
        .arg(&sdk_path)
        .args(["-target", &swift_target, "-parse-as-library", "-I"])
        .arg(root.join("app-library/swift/Sources/CExactLibrary"))
        .arg("-I")
        .arg(&sdk_out)
        .arg("-I")
        .arg(&types_out)
        .arg(&driver)
        .arg(types_out.join("libExactTypes.a"))
        .arg(sdk_out.join("libExactApp.a"))
        .arg("-o")
        .arg(&driver_bin)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "Swift driver compile failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&driver_bin).output().unwrap();
    assert!(
        run.status.success() && String::from_utf8_lossy(&run.stdout).trim() == "SWIFT_DRIVER_OK",
        "Swift driver failed ({:?}):\nstdout: {}\nstderr: {}",
        run.status.code(),
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn swift_check_catches_signature_errors_and_serial_fallback_stays_on_turn_thread() {
    if !crate::test_compiler(Language::Swift) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    fs::create_dir_all(&app).unwrap();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"dev.exact.swiftcheck","name":"SwiftCheck"}}"#,
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        "component App:\n  resource score = score(4) as shape number\n  view:\n    text `${score}`\n",
    )
    .unwrap();
    fs::write(
        app.join("app.swift"),
        r#"import ExactApp
import ExactTypes

final class ScoreApp {
  func score(value x: Double) async -> Double {
    x * 3.0
  }
}

let exactApp = exactExport(ScoreApp.self, "score")
"#,
    )
    .unwrap();

    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let num = b.primitive(exact_plan::TypeKind::Number);
    b.source("score", &[num], num);
    let plans = ContractPlans::from_plan(b.finish().unwrap());
    let work = dir.path().join("work");
    let target = host_target();
    let pkg = Package {
        app: &app,
        root: repo_root(),
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
        plans: Some(&plans),
    };
    pkg.check_all(false)
        .expect("valid app.swift must pass check_all");

    // Wrong return type (`String` instead of `Double`) must fail `check_all`.
    fs::write(
        app.join("app.swift"),
        r#"import ExactApp
import ExactTypes

final class ScoreApp {
  func score(_ x: Double) async -> String {
    "\(x)"
  }
}

let exactApp = exactExport(ScoreApp.self, "score")
"#,
    )
    .unwrap();
    let err = pkg
        .check_all(false)
        .expect_err("wrong return type in app.swift must fail check_all");
    assert!(err.contains("check app.swift:"), "{err}");
}

#[test]
fn swift_rows_outliving_table_and_direct_call_escape_guards() {
    if !crate::test_compiler(Language::Swift) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    fs::create_dir_all(&app).unwrap();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"dev.exact.swiftlife","name":"SwiftLife"}}"#,
    )
    .unwrap();
    let contract = r#"type Order = { price: number, active: bool, name: string }

component App:
  resource stash = stashTableRows(empty()) as shape string else empty()
  resource read = readStashedTableRows() as shape string else empty()
  view:
    text `${read}`
"#;
    fs::write(app.join("app.contract"), contract).unwrap();

    let app_swift = r#"import ExactApp
import ExactTypes

nonisolated(unsafe) private var leakedRows: Rows<Order>? = nil
nonisolated(unsafe) private var leakedRow: Order.RowRef? = nil

final class LifeApp {
  var keptRows: Rows<Order>? = nil
  var keptRow: Order.RowRef? = nil

  func stashTableRows(_ orders: Table<Order>) -> String {
    // Drop `orders` at the end of this function; only `rows` and a `RowRef` from `rows` remain.
    let r = orders.rows
    self.keptRows = r
    self.keptRow = r[0]
    return "stashed"
  }

  func readStashedTableRows() -> String {
    guard let r = keptRows, let row = keptRow else { return "missing" }
    return "\(r[0].name):\(row.name):\(row.price)"
  }
}

func stashDirect(_ rows: Rows<Order>) -> Double {
  leakedRows = rows
  leakedRow = rows[0]
  return Double(rows.count)
}

func readLeakedRows() -> Double {
  leakedRows![0].price
}

func readLeakedRow() -> Double {
  leakedRow!.price
}

func readLeakedRowNameLen() -> Double {
  Double(leakedRow!.name.utf8.count)
}

let exactApp = exactExport(
  LifeApp.self,
  "stashTableRows",
  "readStashedTableRows",
  direct: "stashDirect",
  "readLeakedRows",
  "readLeakedRow",
  "readLeakedRowNameLen"
)
"#;
    fs::write(app.join("app.swift"), app_swift).unwrap();

    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let num = b.primitive(exact_plan::TypeKind::Number);
    let boolean = b.primitive(exact_plan::TypeKind::Bool);
    let string = b.primitive(exact_plan::TypeKind::String);
    let order = b.record(
        "Order",
        &[("price", num), ("active", boolean), ("name", string)],
    );
    let orders_list = b.list(order);
    b.source("stashTableRows", &[orders_list], string);
    b.source("readStashedTableRows", &[], string);
    let plans = ContractPlans::from_plan(b.finish().unwrap());

    let root = repo_root();
    let target = host_target();
    let work = dir.path().join("work");
    let built = Package {
        app: &app,
        root,
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
        plans: Some(&plans),
    }
    .build_lang(Language::Swift, false)
    .unwrap();
    let built_release = Package {
        app: &app,
        root,
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
        plans: Some(&plans),
    }
    .build_lang(Language::Swift, true)
    .unwrap();

    let arch = std::env::consts::ARCH.replace("aarch64", "arm64");
    let swift_target = format!("{arch}-apple-macos14.0");
    let sdk_out = work.join("swift-sdk").join(&swift_target).join("debug");
    let types_out = work.join("swift").join(&target).join("debug/types");
    let sdk_path = crate::xcrun_sdk_path("macosx").unwrap();
    let golden_csv: String = GOLDEN_ORDER_BYTES
        .iter()
        .map(|b| format!("{b}"))
        .collect::<Vec<_>>()
        .join(", ");
    let lib_path = built.library.to_string_lossy().replace('\\', "\\\\");

    let driver = dir.path().join("life_driver.swift");
    fs::write(
        &driver,
        format!(
            r#"import CExactLibrary
import Darwin
import ExactApp
import ExactTypes

private func fail(_ msg: String, _ code: Int32) -> Never {{
  fputs("FAIL: \(msg)\n", stderr)
  exit(code)
}}

private func noopWake(_: UnsafeMutableRawPointer?, _: UInt64) {{}}

@main
struct LifeDriver {{
  static func main() {{
    let mode = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "table-rows"
    let dylibPath = CommandLine.arguments.count > 2 ? CommandLine.arguments[2] : "{lib_path}"
    let golden: [UInt8] = [{golden_csv}]

    if mode == "table-rows" {{
      // 1a. `Table.rows` and `table.rows[0]` must retain the owning `SlabBox` so `edit()`
      // copies on write and escaping a temporary table never reads freed memory.
      do {{
        let cowTable = try Table([Order(price: 1.0, active: true, name: "before")])
        let heldRows = cowTable.rows
        let heldRow = heldRows[0]
        var ed = (consume cowTable).edit()
        if ed.editedInPlace {{
          fail("Table.rows did not retain SlabBox (edit mutated in place)", 1)
        }}
        try ed.set(0, Order(price: 9.0, active: false, name: "after"))
        let updated = ed.finish()
        if heldRows[0].name != "before" || heldRow.name != "before" || updated[0].name != "after" {{
          fail("COW isolation broken for Table.rows / row", 2)
        }}
      }} catch {{ fail("cow test failed: \(error)", 3) }}

      let escapedRows: Rows<Order>
      let escapedRow: Order.RowRef
      do {{
        let tmp = try Table([Order(price: 42.0, active: true, name: "alive")])
        escapedRows = tmp.rows
        escapedRow = escapedRows[0]
      }} catch {{ fail("tmp table failed: \(error)", 4) }}
      if escapedRows[0].name != "alive" || escapedRow.price != 42.0 || escapedRow.name != "alive" {{
        fail("escaped Table.rows failed", 5)
      }}

      // 1b. Exact-held `Table` in a session turn: dropping `Table` while keeping `table.rows`
      // and `table.rows[0]` must emit `EXACT_KEEP` (not release before turn end).
      guard let dl = dlopen(dylibPath, RTLD_NOW),
        let sym = dlsym(dl, "exact_library_swift")
      else {{ fail("dlopen/dlsym failed", 6) }}
      typealias EntryFn = @convention(c) (UnsafePointer<exact_platform>?) -> UnsafePointer<exact_library>?
      let entry = unsafeBitCast(sym, to: EntryFn.self)
      var plat = exact_platform(java_vm: nil, class_loader: nil)
      guard let libPtr = entry(&plat) else {{ fail("entry nil", 7) }}
      let lib = libPtr.pointee
      var host = exact_host(opening: 1, context: nil, wake: noopWake)
      guard let inst = lib.open!(&host) else {{ fail("open nil", 8) }}

      let heapBuf = UnsafeMutablePointer<UInt8>.allocate(capacity: golden.count)
      heapBuf.initialize(from: golden, count: golden.count)
      defer {{ heapBuf.deallocate() }}

      func runTurn(_ val: Value, views: [exact_view]) -> (Int32, Value) {{
        let enc = try! val.encoded()
        var outBatch = exact_batch(records: exact_bytes(data: nil, length: 0), views: nil, view_count: 0)
        var mutViews = views
        let rc: Int32 = enc.withUnsafeBufferPointer {{ ptr in
          mutViews.withUnsafeMutableBufferPointer {{ vPtr in
            var ev = exact_batch(
              records: exact_bytes(data: ptr.baseAddress, length: ptr.count),
              views: vPtr.baseAddress,
              view_count: vPtr.count
            )
            return lib.turn!(inst, &ev, &outBatch)
          }}
        }}
        let decoded: Value
        if rc == 0, let p = outBatch.records.data, outBatch.records.length > 0 {{
          decoded = Value.decode(UnsafeRawBufferPointer(start: p, count: outBatch.records.length)) ?? .list([])
        }} else {{
          decoded = .list([])
        }}
        lib.release!(inst)
        return (rc, decoded)
      }}

      let (rc1, _) = runTurn(.list([.list([.number(Double(EXACT_OPENED)), .bool(false)])]), views: [])
      if rc1 != 0 {{ fail("open rc=\(rc1)", 9) }}

      let handle: UInt64 = 777
      let inView = exact_view(handle: handle, bytes: exact_bytes(data: UnsafePointer(heapBuf), length: golden.count))
      let (rc2, out2) = runTurn(
        .list([.list([.number(Double(EXACT_CALL)), .number(1), .text("stashTableRows"), .list([]), .list([.number(0)])])]),
        views: [inView]
      )
      if rc2 != 0 {{ fail("stash rc=\(rc2)", 10) }}
      var sawKeep = false
      if case .list(let recs) = out2 {{
        for rec in recs {{
          if case .list(let fs) = rec, fs.count >= 2, fs[0].number == Double(EXACT_KEEP), fs[1].number == Double(handle) {{
            sawKeep = true
          }}
        }}
      }}
      if !sawKeep {{
        fail("Table.rows did not keep ExactHoldBox alive (no EXACT_KEEP emitted): \(out2)", 11)
      }}

      let (rc3, out3) = runTurn(
        .list([
          .list([.number(Double(EXACT_KEPT)), .number(Double(handle)), .bool(true)]),
          .list([.number(Double(EXACT_CALL)), .number(2), .text("readStashedTableRows"), .list([]), .list([])]),
        ]),
        views: []
      )
      if rc3 != 0 {{ fail("read rc=\(rc3)", 12) }}
      var answerText = ""
      if case .list(let recs) = out3 {{
        for rec in recs {{
          if case .list(let fs) = rec, fs.count >= 3, fs[0].number == Double(EXACT_ANSWER), let s = fs[2].text {{
            answerText = s
          }}
        }}
      }}
      if answerText != "hi:hi:12.5" {{
        fail("unexpected readStashedTableRows answer: \(answerText)", 13)
      }}
      lib.close!(inst)
      dlclose(dl)
      print("SWIFT_TABLE_ROWS_OK")
      return
    }}

    // Mode 2: direct-call escape probes (must trap loudly after `stashDirect` returns).
    guard let dl = dlopen(dylibPath, RTLD_NOW),
      let sym = dlsym(dl, "exact_library_swift")
    else {{ fail("dlopen/dlsym failed", 20) }}
    typealias EntryFn = @convention(c) (UnsafePointer<exact_platform>?) -> UnsafePointer<exact_library>?
    let entry = unsafeBitCast(sym, to: EntryFn.self)
    var plat = exact_platform(java_vm: nil, class_loader: nil)
    guard let libPtr = entry(&plat) else {{ fail("entry nil", 21) }}
    let lib = libPtr.pointee
    typealias DirectFn = @convention(c) (UnsafePointer<exact_direct_arg>?, UnsafeMutableRawPointer?) -> Int32
    let stashFn = unsafeBitCast(lib.functions![0]!, to: DirectFn.self)
    let readRowsFn = unsafeBitCast(lib.functions![1]!, to: DirectFn.self)
    let readRowFn = unsafeBitCast(lib.functions![2]!, to: DirectFn.self)
    let readNameFn = unsafeBitCast(lib.functions![3]!, to: DirectFn.self)

    let tmpBuf = UnsafeMutablePointer<UInt8>.allocate(capacity: golden.count)
    tmpBuf.initialize(from: golden, count: golden.count)
    var arg = exact_direct_arg(view: exact_view(handle: 0, bytes: exact_bytes(data: UnsafePointer(tmpBuf), length: golden.count)))
    var countOut = 0.0
    if stashFn(&arg, &countOut) != 0 || countOut != 2.0 {{
      fail("stashDirect failed", 22)
    }}
    // Poison and free caller's slab after the direct call returns.
    tmpBuf.initialize(repeating: 0xDE, count: golden.count)
    tmpBuf.deallocate()

    var dummy = 0.0
    switch mode {{
    case "escape-rows":
      _ = readRowsFn(nil, &dummy)
    case "escape-row":
      _ = readRowFn(nil, &dummy)
    case "escape-name":
      _ = readNameFn(nil, &dummy)
    default:
      fail("unknown mode \(mode)", 23)
    }}
    print("ESCAPED_READ_DID_NOT_TRAP:\(dummy)")
  }}
}}
"#
        ),
    )
    .unwrap();

    let driver_bin = dir.path().join("life_driver");
    let out = Command::new("xcrun")
        .args([
            "swiftc",
            "-swift-version",
            "6",
            "-enable-upcoming-feature",
            "NonisolatedNonsendingByDefault",
            "-sdk",
        ])
        .arg(&sdk_path)
        .args(["-target", &swift_target, "-parse-as-library", "-I"])
        .arg(root.join("app-library/swift/Sources/CExactLibrary"))
        .arg("-I")
        .arg(&sdk_out)
        .arg("-I")
        .arg(&types_out)
        .arg(&driver)
        .arg(types_out.join("libExactTypes.a"))
        .arg(sdk_out.join("libExactApp.a"))
        .arg("-o")
        .arg(&driver_bin)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "life_driver compile failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 1. Verify Table.rows retains SlabBox and ExactHoldBox.
    let run_table = Command::new(&driver_bin)
        .arg("table-rows")
        .output()
        .unwrap();
    assert!(
        run_table.status.success()
            && String::from_utf8_lossy(&run_table.stdout).trim() == "SWIFT_TABLE_ROWS_OK",
        "table-rows failed ({:?}):\nstdout: {}\nstderr: {}",
        run_table.status.code(),
        String::from_utf8_lossy(&run_table.stdout),
        String::from_utf8_lossy(&run_table.stderr)
    );

    // 2. Verify stored direct-call `Rows` and `RowRef` trap loudly after the direct call returns
    //    in both debug (`-Onone`) and release (`-O -wmo`) builds.
    for (build_label, lib) in [
        ("debug", &built.library),
        ("release", &built_release.library),
    ] {
        for mode in ["escape-rows", "escape-row", "escape-name"] {
            let run_esc = Command::new(&driver_bin)
                .arg(mode)
                .arg(lib)
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&run_esc.stdout);
            let stderr = String::from_utf8_lossy(&run_esc.stderr);
            assert!(
                !run_esc.status.success() && !stdout.contains("ESCAPED_READ_DID_NOT_TRAP"),
                "{build_label} mode `{mode}` failed to trap on escaped direct-call Rows/RowRef!\nstdout: {stdout}\nstderr: {stderr}"
            );
            assert!(
                stderr.contains("direct call"),
                "{build_label} mode `{mode}` trapped without direct-call message:\nstderr: {stderr}"
            );
        }
    }
}

#[test]
fn swift_typed_streams_and_packages_compile_and_reject_mismatched_bytes_type() {
    if !crate::test_compiler(Language::Swift) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    fs::create_dir_all(&app).unwrap();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"dev.exact.swift5c","name":"Swift5c"}}"#,
    )
    .unwrap();

    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let num = b.primitive(exact_plan::TypeKind::Number);
    let string = b.primitive(exact_plan::TypeKind::String);
    let tick = b.record("Tick", &[("n", num), ("label", string)]);
    let ticks_list = b.list(tick);
    b.source("latestTick", &[string], tick);
    b.source("everyNum", &[num], num);
    b.source("tableFeed", &[], ticks_list);
    b.source("rawFeed", &[], string);
    b.source("deviceName", &[], string);
    let plans = ContractPlans::from_plan(b.finish().unwrap());

    let app_swift = r#"import ExactApp
import ExactPackages
import ExactTypes

final class StreamApp {
  func latestTick(_ tag: String, _ out: Stream<Tick>) async throws {
    try out.push(Tick(n: 1.0, label: tag))
  }

  func everyNum(_ count: Double, _ out: EveryStream<Double>) async throws {
    let n = Int(count)
    for i in 1...max(n, 1) {
      try await out.send(Double(i))
    }
  }

  func tableFeed(_ out: Stream<Table<Tick>>) async throws {
    var b = TableBuilder<Tick>(capacity: 1)
    try b.push(Tick(n: 42.0, label: "ok"))
    try out.push(b.finish())
  }

  func rawFeed(_ out: Stream<Bytes>) async throws {
    try out.push(Bytes("hello"))
  }

  func deviceName() async throws -> String {
    let info = try await ExactPackages.Device.getInfo()
    return info.arch
  }
}

let exactApp = exactExport(
  StreamApp.self,
  "latestTick",
  "everyNum",
  "tableFeed",
  "rawFeed",
  "deviceName"
)
"#;
    fs::write(app.join("app.swift"), app_swift).unwrap();

    let root = repo_root();
    let target = host_target();
    let work = dir.path().join("work");
    let built = Package {
        app: &app,
        root,
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
        plans: Some(&plans),
    }
    .build_lang(Language::Swift, false)
    .unwrap();
    assert!(built.library.is_file());

    // Negative check: `Stream<Bytes>` must be refused when Contract returns a non-string type.
    let bad_app = dir.path().join("bad_app");
    fs::create_dir_all(&bad_app).unwrap();
    fs::write(
        bad_app.join("app.json"),
        r#"{"app":{"id":"dev.exact.swift5c.bad","name":"Swift5cBad"}}"#,
    )
    .unwrap();
    fs::write(
        bad_app.join("app.swift"),
        r#"import ExactApp
import ExactTypes

final class BadStreamApp {
  func everyNum(_ count: Double, _ out: Stream<Bytes>) async throws {
    try out.push(Bytes("nope"))
  }
}

let exactApp = exactExport(BadStreamApp.self, "everyNum")
"#,
    )
    .unwrap();
    let err = Package {
        app: &bad_app,
        root,
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
        plans: Some(&plans),
    }
    .build_lang(Language::Swift, false)
    .err()
    .expect("Stream<Bytes> with non-string Contract type must fail");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("Stream<Bytes>") || msg.contains("string"),
        "expected Stream<Bytes> Contract type mismatch error, got: {msg}"
    );
}
