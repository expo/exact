#![cfg(target_os = "macos")]

//! Automated iOS Simulator + W1 verification for standalone `<input type="search">`:
//! compiles the real production `exact_scene` C/Swift tables, `apple/swift/InsetTextField.swift`,
//! `apple/swift/Field.swift`, and `SEARCH_FIELD_HOOKS` for `iphonesimulator` and runs them on an
//! iOS Simulator via `xcrun simctl spawn`, covering:
//! 1. Standalone `input type="search"` mounts `UISearchTextField` (`InsetSearchTextField` when
//!    padded, `UISearchTextField` when unpadded) with its leading magnifier and clear button even
//!    when `inputmode="numeric"` and `enterkeyhint="done"` override keyboard and return key.
//! 2. Standalone `input type="text" enterkeyhint="search" inputmode="search"` stays
//!    `PlatformTextField` (not `UISearchTextField`).
//! 3. `appearance="none"` (`SceneFlag.fieldBare`) keeps `PlatformTextField` so custom search chrome
//!    is not covered by a second magnifier or native capsule.
//! 4. Custom padding (`FieldInsets`) on `InsetSearchTextField` insets text, editing, placeholder,
//!    magnifier, and clear-button rects identically to `UISearchTextField` on the inset bounds
//!    without double-insetting.
//! 5. Controlled edits (`value=query input=edit`), clear button (`textFieldShouldClear` +
//!    `.editingChanged`), and `readonly` clear refusal work on standalone `UISearchTextField`.
//! 6. Dynamic `FieldHints.search` toggles trigger `prepareFieldTypeSwap` while navigation-bar
//!    `UISearchController` editors (`nativeSearchField`) and adopted prompt fields stay untouched.
//! 7. Paired W1 negative controls verify mutating `r.search != 0` or dropping search insets fails.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

struct SimulatorLease {
    udid: String,
    booted_by_us: bool,
    _guard: std::sync::MutexGuard<'static, ()>,
}

static SIM_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Drop for SimulatorLease {
    fn drop(&mut self) {
        if self.booted_by_us {
            let _ = Command::new("xcrun")
                .args(["simctl", "shutdown", &self.udid])
                .output();
        }
    }
}

fn acquire_simulator() -> Option<SimulatorLease> {
    let guard = SIM_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(udid) = std::env::var("EXACT_TEST_BOOTED_SIMULATOR") {
        if !udid.is_empty() {
            return Some(SimulatorLease {
                udid,
                booted_by_us: false,
                _guard: guard,
            });
        }
    }
    let out = Command::new("xcrun")
        .args(["simctl", "list", "devices", "available", "-j"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let devices = json.get("devices")?.as_object()?;
    let mut runtimes: Vec<(&String, &serde_json::Value)> = devices
        .iter()
        .filter(|(rt, _)| rt.contains("iOS"))
        .collect();
    runtimes.sort_by(|a, b| b.0.cmp(a.0));
    let mut fallback_iphone: Option<String> = None;
    for (_, list) in runtimes {
        let Some(arr) = list.as_array() else {
            continue;
        };
        for dev in arr {
            if !dev
                .get("isAvailable")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                continue;
            }
            let Some(udid) = dev.get("udid").and_then(|v| v.as_str()) else {
                continue;
            };
            let state = dev.get("state").and_then(|v| v.as_str()).unwrap_or("");
            let name = dev.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if state == "Booted" {
                return Some(SimulatorLease {
                    udid: udid.to_owned(),
                    booted_by_us: false,
                    _guard: guard,
                });
            }
            if fallback_iphone.is_none() && name.contains("iPhone") {
                fallback_iphone = Some(udid.to_owned());
            }
        }
    }
    let udid = fallback_iphone?;
    let boot = Command::new("xcrun")
        .args(["simctl", "boot", &udid])
        .output()
        .ok()?;
    if !boot.status.success()
        && !String::from_utf8_lossy(&boot.stderr)
            .contains("Unable to boot device in current state: Booted")
    {
        return None;
    }
    let ready = Command::new("xcrun")
        .args(["simctl", "bootstatus", &udid, "-b"])
        .output()
        .ok()?;
    if !ready.status.success() {
        let _ = Command::new("xcrun")
            .args(["simctl", "shutdown", &udid])
            .output();
        return None;
    }
    Some(SimulatorLease {
        udid,
        booted_by_us: true,
        _guard: guard,
    })
}

fn sim_sdk() -> String {
    let out = Command::new("xcrun")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .output()
        .expect("xcrun --sdk iphonesimulator --show-sdk-path");
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn sim_target() -> String {
    let arch = std::env::consts::ARCH;
    let swift_arch = if arch == "aarch64" { "arm64" } else { "x86_64" };
    format!("{swift_arch}-apple-ios16.0-simulator")
}

fn run_on_sim(sim: &SimulatorLease, bin: &Path) -> std::process::Output {
    Command::new("xcrun")
        .args(["simctl", "spawn", &sim.udid, bin.to_str().unwrap()])
        .output()
        .expect("simctl spawn")
}

fn compile_swift(header: &Path, files: &[&Path], defines: &[&str], out_bin: &Path) {
    let sdk = sim_sdk();
    let triple = sim_target();
    let mut args = vec![
        "swiftc".to_owned(),
        "-parse-as-library".to_owned(),
        "-sdk".to_owned(),
        sdk,
        "-target".to_owned(),
        triple,
        "-swift-version".to_owned(),
        "5".to_owned(),
        "-import-objc-header".to_owned(),
        header.to_str().unwrap().to_owned(),
    ];
    for def in defines {
        args.push("-D".to_owned());
        args.push((*def).to_owned());
    }
    for file in files {
        args.push(file.to_str().unwrap().to_owned());
    }
    args.push("-o".to_owned());
    args.push(out_bin.to_str().unwrap().to_owned());
    let out = Command::new("xcrun")
        .args(&args)
        .output()
        .expect("run swiftc");
    assert!(
        out.status.success(),
        "swiftc failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

const HARNESS_SWIFT: &str = r#"
import Foundation
import ObjectiveC
import UIKit

final class ShownAuthority {
  let raw = OpaquePointer(bitPattern: 0x100)!
}
struct ShownTarget {
  var target: ExactSceneTarget
  let authority = ShownAuthority()
}
struct FieldCapture {
  var isSecure: Bool { false }
  static func editing(_ field: UITextField, allowed: Bool, marked: Bool) -> Self { Self() }
  func extending(_ field: UITextField) -> Self { self }
}
struct FieldComposition {
  var candidate: String?
  var atAssignment: String?
  var settlementText: String? { atAssignment ?? candidate }
}
func fieldComposition(_ text: String, _ capture: FieldCapture) -> FieldComposition {
  FieldComposition(candidate: text)
}
func exact_session_field_edit_queued(
  _ session: UnsafeMutableRawPointer, _ id: UInt32, _ generation: UInt32
) -> Bool { false }

func stringBytes(_ read: (UnsafeMutablePointer<Int>) -> UnsafePointer<UInt8>?) -> String {
  var count = 0
  guard let ptr = read(&count), count > 0 else { return "" }
  return String(decoding: UnsafeBufferPointer(start: ptr, count: count), as: UTF8.self)
}

func exact_snapshot_side_text(
  _ raw: UnsafeRawPointer?, _ table: UInt32, _ key: UInt64,
  _ count: UnsafeMutablePointer<Int>
) -> UnsafePointer<UInt8>? {
  guard let raw, table == SceneTable.fieldhints.rawValue else {
    count.pointee = 0
    return nil
  }
  let snap = Unmanaged<Snapshot>.fromOpaque(raw).takeUnretainedValue()
  guard let entry = snap.placeholderBuffers[UInt32(key)] else {
    count.pointee = 0
    return nil
  }
  count.pointee = entry.1
  return UnsafePointer(entry.0)
}

private final class NativeSearchMarker {
  static let key = unsafeBitCast(NativeSearchMarker.self, to: UnsafeRawPointer.self)
}

@MainActor func markNativeSearchField(_ field: UISearchTextField) {
  objc_setAssociatedObject(
    field, NativeSearchMarker.key, NativeSearchMarker(), .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor func nativeSearchField(_ view: UIView?) -> Bool {
  guard let field = view as? UISearchTextField else { return false }
  return objc_getAssociatedObject(field, NativeSearchMarker.key) != nil
}

@MainActor func searchFieldOwner(_ field: UITextField) -> SessionView? { nil }
@MainActor func searchKeyboardDefaults(
    _ field: UITextField, _ keyboard: inout UIKeyboardType, _ correction: inout UITextAutocorrectionType
) {}
var postedTexts: [(UInt32, String)] = []

func postFieldText(
  _ session: UnsafeMutableRawPointer, _ target: UnsafePointer<ExactSceneTarget>,
  _ identity: OpaquePointer, _ bytes: UnsafePointer<UInt8>?, _ count: Int,
  _ capture: FieldCapture, _ queued: UnsafeMutablePointer<Bool>
) -> Bool {
  let text =
    bytes.map { String(decoding: UnsafeBufferPointer(start: $0, count: count), as: UTF8.self) }
    ?? ""
  postedTexts.append((target.pointee.node, text))
  queued.pointee = true
  return true
}

final class Snapshot {
  var raw: UnsafeMutableRawPointer { Unmanaged.passUnretained(self).toOpaque() }
  var header = ExactSceneHeader()
  var nodes: [UInt32: ExactSceneNode] = [:]
  var texts: [UInt32: String] = [:]
  var fonts: [UInt32: Float] = [:]
  var colours: [UInt32: ExactSceneTextColour] = [:]
  var insets: [UInt32: ExactSceneFieldInsets] = [:]
  var hints: [UInt32: ExactSceneFieldHints] = [:]
  var placeholderBuffers: [UInt32: (UnsafeMutablePointer<UInt8>, Int)] = [:]
  var inertIds = Set<UInt32>()

  init() {
    header.revision = 1
    header.generation = 1
  }

  deinit {
    for (_, (ptr, _)) in placeholderBuffers { ptr.deallocate() }
  }

  func setPlaceholder(_ id: UInt32, _ value: String) {
    if let old = placeholderBuffers.removeValue(forKey: id) { old.0.deallocate() }
    let bytes = Array(value.utf8)
    let buf = UnsafeMutablePointer<UInt8>.allocate(capacity: max(1, bytes.count))
    bytes.withUnsafeBufferPointer {
      if let base = $0.baseAddress { buf.initialize(from: base, count: bytes.count) }
    }
    placeholderBuffers[id] = (buf, bytes.count)
  }

  func node(_ id: UInt32) -> ExactSceneNode? { nodes[id] }
  func text(_ id: UInt32) -> String { texts[id] ?? "" }
  func font(_ id: UInt32) -> Float? { fonts[id] }
  func inert(_ id: UInt32) -> Bool { inertIds.contains(id) }
  func acceptsTarget(_ id: UInt32, generation: UInt32) -> Bool {
    !inert(id) && node(id)?.generation == generation
  }
  func shown(_ target: ExactSceneTarget) -> ShownTarget? { ShownTarget(target: target) }
  func row<T>(_ id: UInt32, _ table: SceneTable) -> T? {
    switch table {
    case .fieldhints: return hints[id] as? T
    case .textcolour: return colours[id] as? T
    case .fieldinsets: return insets[id] as? T
    default: return nil
    }
  }
}

final class PromptTextField: UITextField {}

final class SessionView: UIView {
  var session: UnsafeMutableRawPointer? = UnsafeMutableRawPointer.allocate(byteCount: 8, alignment: 8)
  var snapshot: Snapshot? = Snapshot()
  var views: [UInt32: UIView] = [:]
  var fieldValues: [UInt32: String] = [:]
  var dirtyFields: [UInt32: String?] = [:]
  var changeDrafts: [UInt32: FieldChangeDraft] = [:]
  var composingFields: [UInt32: FieldComposition] = [:]
  var postedRuns = 0
  var acknowledgement: CFRunLoopObserver?

  deinit { session?.deallocate() }
  func worked(_ kind: String, _ id: UInt32) {}
  func listensToFieldEdits() -> Bool { true }
  func refuse(_ msg: String) {}
  func rememberFloatingSearch(_ field: UITextField) {}
  func sessionError() -> String { "err" }
  func runPosted(shown: Bool = false) {}
  func platformFont(_ id: UInt32) -> UIFont {
    UIFont.systemFont(ofSize: CGFloat(snapshot?.font(id) ?? 17))
  }
  func packedControlColour(_ light: UInt32, _ dark: UInt32) -> UIColor {
    UIColor(
      red: CGFloat(light >> 24 & 255) / 255, green: CGFloat(light >> 16 & 255) / 255,
      blue: CGFloat(light >> 8 & 255) / 255, alpha: CGFloat(light & 255) / 255)
  }
  func deliverFieldInput(
    _ session: UnsafeMutableRawPointer, _ target: ExactSceneTarget, _ delivered: String,
    _ capture: FieldCapture
  ) {
    guard let shown = snapshot?.shown(target) else { settleFields(); return }
    _ = deliverText(shown, delivered, capture: capture)
  }
  func compositionCapture(_ id: UInt32, extending capture: FieldCapture) -> FieldCapture { capture }
  func retainCompositionCapture(_ id: UInt32, _ capture: FieldCapture) {}
  func clearCompositionCapture(_ id: UInt32) {}
  func consumeQueuedFieldCapture(_ id: UInt32, _ capture: FieldCapture) {}
  func rememberFieldDelivery(_ id: UInt32, _ value: String) {}
  func settleFieldDelivery(_ id: UInt32, _ field: UITextField) {}
  func holdUnpostedFieldCapture(_ id: UInt32, _ field: UITextField, _ composition: FieldComposition) {}
  func clearUnpostedFieldCapture(_ field: UITextField) {}
}

#if UNPADDED
extension SessionView {
  typealias PlatformTextField = UITextField
  typealias PlatformSearchField = UISearchTextField
  @inline(__always) func applyFieldInsets(_ field: UITextField, _ id: UInt32) {}
  @inline(__always) func fieldContentInsets(_ id: UInt32) -> UIEdgeInsets { .zero }
}
#endif

@MainActor
@main
struct Runner {
  static func fail(_ msg: String) -> Never {
    fputs("FAIL: \(msg)\n", stderr)
    exit(1)
  }
  static func check(_ cond: Bool, _ msg: String) {
    if !cond { fail(msg) }
  }
  static func near(_ a: CGRect, _ b: CGRect) -> Bool {
    abs(a.minX - b.minX) < 0.01 && abs(a.minY - b.minY) < 0.01
      && abs(a.width - b.width) < 0.01 && abs(a.height - b.height) < 0.01
  }
  static func makeNode(_ id: UInt32, flags: UInt32) -> ExactSceneNode {
    var n = ExactSceneNode()
    n.node = id
    n.generation = 1
    n.kind = SceneKind.field.rawValue
    n.flags = flags
    return n
  }
  static func makeHints(
    _ id: UInt32, keyboard: UInt32, returnkey: UInt32, search: UInt32
  ) -> ExactSceneFieldHints {
    var h = ExactSceneFieldHints()
    h.node = id
    h.capitalization = 1
    h.keyboard = keyboard
    h.returnkey = returnkey
    h.search = search
    return h
  }

  static func main() {
    let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
    let host = SessionView(frame: window.bounds)
    window.addSubview(host)
    let snap = host.snapshot!
    let baseFlags = SceneFlag.editable | SceneFlag.fieldPolicy | SceneFlag.fieldInput | SceneFlag.fieldComputed

    // Node 1: standalone input type="search" with enterkeyhint="done" (1) & inputmode="numeric" (2).
    snap.nodes[1] = makeNode(1, flags: baseFlags)
    snap.hints[1] = makeHints(1, keyboard: 2, returnkey: 1, search: 1)
    snap.setPlaceholder(1, "Search foods")
    snap.texts[1] = ""

    let t1 = singleLineFieldType(host, 1, baseFlags)
    check(
      t1 == SessionView.PlatformSearchField.self,
      "standalone search input must select PlatformSearchField even with done/numeric overrides")
    let searchField = (t1!.init() as! UITextField)
    searchField.frame = CGRect(x: 24, y: 60, width: 342, height: 44)
    searchField.tag = 1
    host.views[1] = searchField
    host.addSubview(searchField)
    host.installField(searchField)
    searchField.font = .systemFont(ofSize: 29)
    searchField.adjustsFontForContentSizeCategory = false
    host.fieldFace(1)
    check(
      searchField.font == host.platformFont(1) && searchField.adjustsFontForContentSizeCategory,
      "standalone search must follow the scene font even when header search is linked")
    searchField.layoutIfNeeded()

    check(
      searchField is UISearchTextField,
      "standalone search input must mount a UISearchTextField")
    check(
      searchField.leftView != nil,
      "standalone UISearchTextField must expose the leading magnifier leftView")
    check(
      searchField.clearButtonMode != .never,
      "standalone UISearchTextField must keep the clear button enabled")
    check(
      searchField.keyboardType == .numberPad && searchField.returnKeyType == .done,
      "inputmode/enterkeyhint overrides must apply to the mounted UISearchTextField")
    check(
      searchField.placeholder == "Search foods",
      "standalone UISearchTextField must apply its placeholder")

    #if !UNPADDED
    // Custom padding on standalone UISearchTextField: verify absolute laid-out frames against
    // an unpadded baseline UISearchTextField of the same 340x44 size in both LTR and RTL.
    searchField.frame = CGRect(x: 24, y: 60, width: 340, height: 44)
    searchField.semanticContentAttribute = .forceLeftToRight
    var edges = ExactSceneFieldInsets()
    edges.node = 1
    edges.top = 6
    edges.right = 12
    edges.bottom = 8
    edges.left = 16
    snap.insets[1] = edges
    host.fieldFace(1)
    searchField.layoutIfNeeded()

    let baseLTR = UISearchTextField(frame: searchField.frame)
    baseLTR.semanticContentAttribute = .forceLeftToRight
    baseLTR.font = searchField.font
    baseLTR.placeholder = searchField.placeholder
    host.addSubview(baseLTR)
    baseLTR.layoutIfNeeded()

    let b = searchField.bounds
    let baseLTRMagRect = baseLTR.leftViewRect(forBounds: b)
    let padLTRMagRect = searchField.leftViewRect(forBounds: b)
    let baseLTRMagFrame = baseLTR.leftView!.frame
    let padLTRMagFrame = searchField.leftView!.frame
    let baseLTRText = baseLTR.textRect(forBounds: b)
    let padLTRText = searchField.textRect(forBounds: b)
    let baseLTREdit = baseLTR.editingRect(forBounds: b)
    let padLTREdit = searchField.editingRect(forBounds: b)
    let baseLTRClear = baseLTR.clearButtonRect(forBounds: b)
    let padLTRClear = searchField.clearButtonRect(forBounds: b)
    let baseLTRGap = baseLTRText.minX - baseLTRMagRect.maxX
    let padLTRGap = padLTRText.minX - padLTRMagRect.maxX

    print(
      "LTR base mag=\(baseLTRMagFrame) text=\(baseLTRText) clear=\(baseLTRClear) gap=\(baseLTRGap)"
    )
    print(
      "LTR pad  mag=\(padLTRMagFrame) text=\(padLTRText) clear=\(padLTRClear) gap=\(padLTRGap)"
    )

    check(
      abs((padLTRMagRect.minX - baseLTRMagRect.minX) - 16) < 0.5,
      "InsetSearchTextField LTR leftViewRect minX must shift right by +left (16): base=\(baseLTRMagRect) pad=\(padLTRMagRect)")
    check(
      abs((padLTRMagFrame.minX - baseLTRMagFrame.minX) - 16) < 0.5,
      "InsetSearchTextField LTR laid-out magnifier frame must shift right by +left (16): base=\(baseLTRMagFrame) pad=\(padLTRMagFrame)")
    check(
      abs((padLTRText.minX - baseLTRText.minX) - 16) < 0.5,
      "InsetSearchTextField LTR textRect minX must shift right by +left (16): base=\(baseLTRText) pad=\(padLTRText)")
    check(
      abs((padLTREdit.minX - baseLTREdit.minX) - 16) < 0.5,
      "InsetSearchTextField LTR editingRect minX must shift right by +left (16): base=\(baseLTREdit) pad=\(padLTREdit)")
    check(
      abs((baseLTRClear.maxX - padLTRClear.maxX) - 12) < 0.5,
      "InsetSearchTextField LTR clearButtonRect maxX must shift left by -right (12): base=\(baseLTRClear) pad=\(padLTRClear)")
    check(
      abs(padLTRGap - baseLTRGap) < 0.5,
      "InsetSearchTextField LTR magnifier-to-text gap must stay constant: base=\(baseLTRGap) pad=\(padLTRGap)")

    // RTL standalone UISearchTextField with the same 340x44 size and asymmetric insets.
    let baseRTL = UISearchTextField(frame: CGRect(x: 24, y: 120, width: 340, height: 44))
    baseRTL.semanticContentAttribute = .forceRightToLeft
    baseRTL.font = searchField.font
    baseRTL.placeholder = searchField.placeholder
    host.addSubview(baseRTL)
    baseRTL.layoutIfNeeded()

    let padRTL = InsetSearchTextField(frame: baseRTL.frame)
    padRTL.semanticContentAttribute = .forceRightToLeft
    padRTL.font = searchField.font
    padRTL.placeholder = searchField.placeholder
    padRTL.contentInsets = UIEdgeInsets(top: 6, left: 16, bottom: 8, right: 12)
    host.addSubview(padRTL)
    padRTL.layoutIfNeeded()

    let baseRTLMagRect = baseRTL.rightViewRect(forBounds: b)
    let padRTLMagRect = padRTL.rightViewRect(forBounds: b)
    let baseRTLMagFrame = baseRTL.leftView!.frame
    let padRTLMagFrame = padRTL.leftView!.frame
    let baseRTLText = baseRTL.textRect(forBounds: b)
    let padRTLText = padRTL.textRect(forBounds: b)
    let baseRTLEdit = baseRTL.editingRect(forBounds: b)
    let padRTLEdit = padRTL.editingRect(forBounds: b)
    let baseRTLClear = baseRTL.clearButtonRect(forBounds: b)
    let padRTLClear = padRTL.clearButtonRect(forBounds: b)
    let baseRTLGap = baseRTLMagRect.minX - baseRTLText.maxX
    let padRTLGap = padRTLMagRect.minX - padRTLText.maxX

    print(
      "RTL base mag=\(baseRTLMagFrame) magRect=\(baseRTLMagRect) text=\(baseRTLText) clear=\(baseRTLClear) gap=\(baseRTLGap)"
    )
    print(
      "RTL pad  mag=\(padRTLMagFrame) magRect=\(padRTLMagRect) text=\(padRTLText) clear=\(padRTLClear) gap=\(padRTLGap)"
    )

    check(
      abs((baseRTLMagRect.maxX - padRTLMagRect.maxX) - 12) < 0.5,
      "InsetSearchTextField RTL rightViewRect maxX must shift left by -right (12): base=\(baseRTLMagRect) pad=\(padRTLMagRect)")
    check(
      abs((baseRTLMagFrame.maxX - padRTLMagFrame.maxX) - 12) < 0.5,
      "InsetSearchTextField RTL laid-out magnifier frame must shift left by -right (12): base=\(baseRTLMagFrame) pad=\(padRTLMagFrame)")
    check(
      abs((baseRTLText.maxX - padRTLText.maxX) - 12) < 0.5,
      "InsetSearchTextField RTL textRect maxX must shift left by -right (12): base=\(baseRTLText) pad=\(padRTLText)")
    check(
      abs((baseRTLEdit.maxX - padRTLEdit.maxX) - 12) < 0.5,
      "InsetSearchTextField RTL editingRect maxX must shift left by -right (12): base=\(baseRTLEdit) pad=\(padRTLEdit)")
    check(
      abs((padRTLClear.minX - baseRTLClear.minX) - 16) < 0.5,
      "InsetSearchTextField RTL clearButtonRect minX must shift right by +left (16): base=\(baseRTLClear) pad=\(padRTLClear)")
    check(
      abs(padRTLGap - baseRTLGap) < 0.5,
      "InsetSearchTextField RTL magnifier-to-text gap must stay constant: base=\(baseRTLGap) pad=\(padRTLGap)")

    // Clearing insets restores the unpadded UISearchTextField geometry.
    snap.insets.removeValue(forKey: 1)
    host.fieldFace(1)
    searchField.layoutIfNeeded()
    check(
      near(searchField.textRect(forBounds: b), baseLTR.textRect(forBounds: b)),
      "clearing FieldInsets must restore unpadded UISearchTextField textRect")
    check(
      near(searchField.leftView!.frame, baseLTR.leftView!.frame),
      "clearing FieldInsets must restore unpadded UISearchTextField magnifier frame")
    baseLTR.removeFromSuperview()
    baseRTL.removeFromSuperview()
    padRTL.removeFromSuperview()
    #endif

    // Controlled edits and clearing on the standalone UISearchTextField.
    check(
      searchField.delegate === host,
      "installField must wire SessionView as delegate on standalone UISearchTextField")
    check(
      searchField.actions(forTarget: host, forControlEvent: .editingChanged)?.contains("edit:")
        == true,
      "installField must register edit(_:) for .editingChanged on standalone UISearchTextField")
    postedTexts.removeAll()
    searchField.text = "apple"
    host.edit(searchField)
    check(
      postedTexts.last?.0 == 1 && postedTexts.last?.1 == "apple",
      "typing in standalone UISearchTextField must post controlled edit")
    snap.texts[1] = "apple"
    host.fieldFace(1)
    host.settleFields()
    check(searchField.text == "apple", "controlled echo must preserve typed text")

    check(
      host.textFieldShouldClear(searchField),
      "editable standalone UISearchTextField must permit clear button")
    searchField.text = ""
    host.edit(searchField)
    check(
      postedTexts.last?.0 == 1 && postedTexts.last?.1 == "",
      "clearing standalone UISearchTextField must post empty edit")
    snap.texts[1] = ""
    host.fieldFace(1)
    host.settleFields()
    check((searchField.text ?? "").isEmpty, "controlled clear echo must empty text")

    snap.nodes[1] = makeNode(1, flags: baseFlags | SceneFlag.fieldReadonly)
    check(
      !host.textFieldShouldClear(searchField),
      "readonly standalone UISearchTextField must refuse clear button")
    snap.nodes[1] = makeNode(1, flags: baseFlags)

    // Node 2: input type="text" with enterkeyhint="search" (4) & inputmode="search" (7).
    snap.nodes[2] = makeNode(2, flags: baseFlags)
    snap.hints[2] = makeHints(2, keyboard: 7, returnkey: 4, search: 0)
    let t2 = singleLineFieldType(host, 2, baseFlags)
    check(
      t2 == SessionView.PlatformTextField.self,
      "input type=text with search keyboard/return hints must stay PlatformTextField")
    let textField = (t2!.init() as! UITextField)
    textField.tag = 2
    host.views[2] = textField
    host.addSubview(textField)
    host.installField(textField)
    host.fieldFace(2)
    check(
      !(textField is UISearchTextField),
      "input type=text with search traits must not mount UISearchTextField")
    check(
      textField.keyboardType == .webSearch && textField.returnKeyType == .search,
      "input type=text still receives webSearch keyboard and search return key")

    // Node 3: input type="search" with appearance="none" (SceneFlag.fieldBare).
    let bareFlags = baseFlags | SceneFlag.fieldBare
    snap.nodes[3] = makeNode(3, flags: bareFlags)
    snap.hints[3] = makeHints(3, keyboard: 7, returnkey: 4, search: 1)
    let t3 = singleLineFieldType(host, 3, bareFlags)
    check(
      t3 == SessionView.PlatformTextField.self,
      "appearance=none search input must stay PlatformTextField")

    // Dynamic type flip on node 2 (text -> search -> text) triggers prepareFieldTypeSwap.
    snap.hints[2]!.search = 1
    var gates = Set<UInt32>()
    var geometry: [UInt32] = []
    var replaced: [UInt32] = []
    prepareFieldTypeSwap(host, snap, [2], &gates, &geometry, &replaced)
    check(
      gates.contains(2) && geometry.contains(2) && replaced.contains(2),
      "flipping FieldHints.search 0->1 must schedule field swap in gates/geometry/replaced")
    let swapped = (singleLineFieldType(host, 2, baseFlags)!.init() as! UITextField)
    check(swapped is UISearchTextField, "flipped node 2 must mount UISearchTextField")
    host.views[2] = swapped
    snap.hints[2]!.search = 0
    gates.removeAll(); geometry.removeAll(); replaced.removeAll()
    prepareFieldTypeSwap(host, snap, [2], &gates, &geometry, &replaced)
    check(
      gates.contains(2) && geometry.contains(2) && replaced.contains(2),
      "flipping FieldHints.search 1->0 must schedule field swap back to PlatformTextField")

    // Node 4: navigation-bar-adopted UISearchController editor stays untouched.
    let sc = UISearchController(searchResultsController: nil)
    let navEditor = sc.searchBar.searchTextField
    markNativeSearchField(navEditor)
    snap.nodes[4] = makeNode(4, flags: baseFlags)
    snap.hints[4] = makeHints(4, keyboard: 7, returnkey: 4, search: 1)
    host.views[4] = navEditor
    let headerFont = UIFont.systemFont(ofSize: 23)
    navEditor.font = headerFont
    navEditor.adjustsFontForContentSizeCategory = false
    host.fieldFace(4)
    check(
      navEditor.font == headerFont && !navEditor.adjustsFontForContentSizeCategory,
      "the header editor must keep its own font and scaling")
    gates.removeAll(); geometry.removeAll(); replaced.removeAll()
    prepareFieldTypeSwap(host, snap, [4], &gates, &geometry, &replaced)
    check(
      gates.isEmpty && geometry.isEmpty && replaced.isEmpty && host.views[4] === navEditor,
      "navigation-bar UISearchController editor must never be replaced by prepareFieldTypeSwap")

    // Node 5: adopted alert prompt UITextField subclass keeps its identity.
    let prompt = PromptTextField()
    snap.nodes[5] = makeNode(5, flags: baseFlags)
    snap.hints[5] = makeHints(5, keyboard: 7, returnkey: 4, search: 1)
    host.views[5] = prompt
    check(
      singleLineFieldType(host, 5, baseFlags) == PromptTextField.self,
      "adopted prompt field subclass must retain its class")
    gates.removeAll(); geometry.removeAll(); replaced.removeAll()
    prepareFieldTypeSwap(host, snap, [5], &gates, &geometry, &replaced)
    check(
      gates.isEmpty && geometry.isEmpty && replaced.isEmpty,
      "adopted prompt field must not be swapped")

    _ = window
    print("STANDALONE_SEARCH_SIM_PASSED")
    exit(0)
  }
}
"#;

#[test]
fn standalone_search_field_mounts_uisearchtextfield_with_padding_and_controlled_edits() {
    let root = repo_root();
    let field_src = format!(
        "{}\n{}",
        fs::read_to_string(root.join("apple/swift/Field.swift")).unwrap(),
        fs::read_to_string(root.join("apple/swift/SearchFont.swift")).unwrap()
    );
    let insets_src = fs::read_to_string(root.join("apple/swift/InsetTextField.swift")).unwrap();
    let hooks_src = format!(
        "import UIKit\n{}",
        exact_apple_tool::build::SEARCH_FIELD_HOOKS
    );

    let tmp = tempfile::tempdir().unwrap();
    let header_path = tmp.path().join("Scene.h");
    let scene_path = tmp.path().join("Scene.swift");
    let field_path = tmp.path().join("Field.swift");
    let insets_path = tmp.path().join("InsetTextField.swift");
    let hooks_path = tmp.path().join("SearchHooks.swift");
    let harness_path = tmp.path().join("Harness.swift");

    fs::write(&header_path, exact_scene::NATIVE_C_HEADER).unwrap();
    fs::write(&scene_path, exact_scene::NATIVE_SWIFT).unwrap();
    fs::write(&field_path, &field_src).unwrap();
    fs::write(&insets_path, &insets_src).unwrap();
    fs::write(&hooks_path, &hooks_src).unwrap();
    fs::write(&harness_path, HARNESS_SWIFT).unwrap();

    let defines = [
        "FIELD",
        "NATIVE_HINTS",
        "FIELD_POLICY",
        "FIELD_INPUT",
        "FIELD_CHANGE",
        "CAPTURED_SHOWN",
    ];
    let padded_bin = tmp.path().join("standalone_search_padded");
    compile_swift(
        &header_path,
        &[
            &scene_path,
            &field_path,
            &insets_path,
            &hooks_path,
            &harness_path,
        ],
        &defines,
        &padded_bin,
    );

    let unpadded_defines = [
        "FIELD",
        "NATIVE_HINTS",
        "FIELD_POLICY",
        "FIELD_INPUT",
        "FIELD_CHANGE",
        "CAPTURED_SHOWN",
        "UNPADDED",
    ];
    let unpadded_bin = tmp.path().join("standalone_search_unpadded");
    compile_swift(
        &header_path,
        &[&scene_path, &field_path, &hooks_path, &harness_path],
        &unpadded_defines,
        &unpadded_bin,
    );

    // W1 negative control 1: ignoring FieldHints.search must fail the simulator check.
    let seeded_hooks = hooks_src.replacen("r.search != 0", "false", 1);
    assert_ne!(seeded_hooks, hooks_src);
    let seeded_hooks_path = tmp.path().join("SearchHooksSeeded.swift");
    fs::write(&seeded_hooks_path, &seeded_hooks).unwrap();
    let seeded_search_bin = tmp.path().join("standalone_search_seed_type");
    compile_swift(
        &header_path,
        &[
            &scene_path,
            &field_path,
            &insets_path,
            &seeded_hooks_path,
            &harness_path,
        ],
        &defines,
        &seeded_search_bin,
    );

    // W1 negative control 2: dropping search contentInsets must fail the padding check.
    let seeded_insets = insets_src.replacen(
        "else if let inset = field as? InsetSearchTextField {\n      inset.contentInsets = insets",
        "else if let inset = field as? InsetSearchTextField {\n      inset.contentInsets = .zero",
        1,
    );
    assert_ne!(seeded_insets, insets_src);
    let seeded_insets_path = tmp.path().join("InsetTextFieldSeeded.swift");
    fs::write(&seeded_insets_path, &seeded_insets).unwrap();
    let seeded_insets_bin = tmp.path().join("standalone_search_seed_insets");
    compile_swift(
        &header_path,
        &[
            &scene_path,
            &field_path,
            &seeded_insets_path,
            &hooks_path,
            &harness_path,
        ],
        &defines,
        &seeded_insets_bin,
    );

    let Some(sim) = acquire_simulator() else {
        eprintln!("no iOS Simulator runtime available; verified compilation only");
        return;
    };

    for (label, bin) in [("padded", &padded_bin), ("unpadded", &unpadded_bin)] {
        let res = run_on_sim(&sim, bin);
        let stdout = String::from_utf8_lossy(&res.stdout);
        let stderr = String::from_utf8_lossy(&res.stderr);
        assert!(
            res.status.success() && stdout.contains("STANDALONE_SEARCH_SIM_PASSED"),
            "{label} simulator probe failed:\nstatus={:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            res.status
        );
        eprintln!("[{label}]\n{stdout}");
    }

    let seed_type = run_on_sim(&sim, &seeded_search_bin);
    assert!(
        !seed_type.status.success(),
        "W1 negative control 1 (ignoring FieldHints.search) MUST fail"
    );
    assert!(
        String::from_utf8_lossy(&seed_type.stderr).contains("must select PlatformSearchField"),
        "unexpected W1 search-type seed stderr: {}",
        String::from_utf8_lossy(&seed_type.stderr)
    );

    let seed_insets = run_on_sim(&sim, &seeded_insets_bin);
    assert!(
        !seed_insets.status.success(),
        "W1 negative control 2 (dropping InsetSearchTextField insets) MUST fail"
    );
    assert!(
        String::from_utf8_lossy(&seed_insets.stderr).contains("InsetSearchTextField"),
        "unexpected W1 insets seed stderr: {}",
        String::from_utf8_lossy(&seed_insets.stderr)
    );
}
