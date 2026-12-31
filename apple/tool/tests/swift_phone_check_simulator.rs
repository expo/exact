//! Builds a standalone release iOS Simulator app (`dev.exact.appcode`) written in Swift (`app.swift`)
//! with direct functions called from `app.ts`, a SwiftPM package (resources + C++), Apple system
//! frameworks (`CryptoKit`, `Accelerate`, `UIKit`), concurrent HTTP requests, 4,096-row tables,
//! and every Exact service (`timers`, `life`, `secrets` + hardware keys, `files` + `blocking` +
//! `watch`, `background`). Leaves the verified release `.app` in `target/phone-check/ios/` and
//! verifies all 11 `PHONE <check> OK:` lines on a freshly created and deleted iOS Simulator.

#![cfg(target_os = "macos")]

#[allow(dead_code)]
#[path = "support/automation.rs"]
mod automation;

use exact_apple_tool::build;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("canonical repo root")
}

fn copy_bundle(src: &Path, dst: &Path) {
    if dst.exists() {
        fs::remove_dir_all(dst).expect("remove previous target/phone-check/ios bundle");
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).expect("create target/phone-check/ios");
    }
    let status = Command::new("/usr/bin/ditto")
        .arg(src)
        .arg(dst)
        .status()
        .expect("run ditto");
    assert!(
        status.success(),
        "ditto {} -> {} failed",
        src.display(),
        dst.display()
    );
}

const CONTRACT: &str = r#"type Order = {
  price: number,
  quantity: number,
  active: bool,
  name: string,
}

type DirectSummary = {
  amount: number,
  count: number,
}

type ProbeLine = {
  id: string,
  line: string,
}

component App:
  resource directCheck = checkDirect(50) as shape string else empty()
  resource auto = runAuto(directCheck) as shape ProbeLine[] else empty()
  mutation bgRefreshOut as shape string
  mutation bgProcessOut as shape string
  action runBgRefresh:
    send bgRefreshOut = bgRefresh()
  action runBgProcess:
    send bgProcessOut = bgProcess()
  view:
    scroll width="100%" height="100%":
      column gap=8 padding=16:
        text "Exact Swift App Code Phone Check"
        for row in auto key=row.id:
          text row.line
"#;

const APP_TS: &str = r#"import { summarizeDirect } from "exact:app";
import { table } from "exact:table";

export function checkDirect(least: number): string {
  const orders = table.Order([
    { price: 20, quantity: 3, active: true, name: "cheap" },
    { price: 55, quantity: 2, active: true, name: "alpha" },
    { price: 80, quantity: 1, active: false, name: "off" },
    { price: 60, quantity: 3, active: true, name: "beta" },
  ]);
  const out = summarizeDirect(orders, least);
  if (out.amount !== 290 || out.count !== 2) {
    return `WRONG: amount=${out.amount} count=${out.count}`;
  }
  return `amount=${out.amount} count=${out.count}`;
}
"#;

const APP_JSON: &str = r#"{
  "name": "PhoneCheckSwift",
  "app": {
    "id": "dev.exact.appcode",
    "name": "PhoneCheckSwift"
  },
  "host": {
    "ios": { "minimumOS": "18.0" }
  },
  "grants": [
    "net.fetch http://127.0.0.1:18422",
    "secret.keep phone_secret",
    "secret.keep enclave_key",
    "secret.keep peer_key",
    "background.sync"
  ],
  "background_tasks": [
    { "id": "refresh", "kind": "refresh", "handler": "bgRefresh" },
    { "id": "process", "kind": "processing", "handler": "bgProcess" }
  ],
  "code": {
    "swift": {
      "packages": ["Packages/PhoneKit"],
      "frameworks": ["Accelerate", "CryptoKit", "UIKit"],
      "ios": {
        "infoPlist": {
          "ExactPhoneCheckKey": { "env": "EXACT_PHONE_CHECK_SWIFT_KEY" },
          "LSApplicationQueriesSchemes": ["exactphonecheck"]
        }
      }
    }
  }
}"#;

const APP_SWIFT: &str = r#"import Accelerate
import CryptoKit
import Darwin
import ExactApp
import ExactTypes
import Foundation
import PhoneKit
import UIKit

func summarizeDirect(_ orders: Rows<Order>, _ least: Double) -> DirectSummary {
  var amount = 0.0
  var count = 0.0
  for row in orders {
    if row.active && row.price >= least {
      amount += row.price * row.quantity
      count += 1.0
    }
  }
  return DirectSummary(amount: amount, count: count)
}

private func emit(_ line: String) {
  fputs(line + "\n", stderr)
  fflush(stderr)
}

private func record(_ name: String, _ detail: String, ok: Bool) -> ProbeLine {
  let line = ok ? "PHONE \(name) OK: \(detail)" : "PHONE \(name) WRONG: \(detail)"
  emit(line)
  return ProbeLine(id: name, line: line)
}

/// Starts a one-shot loopback HTTP/1.1 server on `127.0.0.1:port` answering `count` concurrent
/// requests before closing its listen socket.
private func startLoopbackServer(port: UInt16, count: Int) -> Int32 {
  let fd = socket(AF_INET, SOCK_STREAM, 0)
  guard fd >= 0 else { return -1 }
  var yes: Int32 = 1
  setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, socklen_t(MemoryLayout<Int32>.size))
  var addr = sockaddr_in()
  addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
  addr.sin_family = sa_family_t(AF_INET)
  addr.sin_port = port.bigEndian
  addr.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
  let bound = withUnsafePointer(to: &addr) {
    $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
      bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
    }
  }
  guard bound == 0, listen(fd, 32) == 0 else {
    close(fd)
    return -1
  }
  Thread.detachNewThread {
    let reply = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
    let replyBytes = Array(reply.utf8)
    for _ in 0..<count {
      var clientAddr = sockaddr()
      var clientLen = socklen_t(MemoryLayout<sockaddr>.size)
      let cfd = accept(fd, &clientAddr, &clientLen)
      if cfd < 0 { break }
      Thread.detachNewThread {
        var reqBuf = [UInt8](repeating: 0, count: 1024)
        _ = read(cfd, &reqBuf, reqBuf.count)
        usleep(10_000)
        _ = replyBytes.withUnsafeBytes { write(cfd, $0.baseAddress, $0.count) }
        close(cfd)
      }
    }
    close(fd)
  }
  return fd
}

final class App {
  private var cached: Table<ProbeLine>?
  private var keptOrders: Table<Order>?

  func bgRefresh() async throws -> String {
    try await Files.Private.write("bg-log.txt", string: "refresh@\(nowMs())")
    return "bg-refresh-ok"
  }

  func bgProcess() async throws -> String {
    try await Files.Private.write("bg-log.txt", string: "process@\(nowMs())")
    return "bg-process-ok"
  }

  func runAuto(_ directCheck: String) async throws -> Table<ProbeLine> {
    if directCheck.isEmpty {
      return Table<ProbeLine>()
    }
    if let existing = cached {
      return existing
    }
    var lines: [ProbeLine] = []
    lines.append(probeTables())
    lines.append(await probeConcurrent())
    let directOk = !directCheck.hasPrefix("WRONG:")
    lines.append(record("direct", directCheck, ok: directOk))
    lines.append(probePackage())
    lines.append(probeFramework())
    lines.append(await probeTimers())
    lines.append(await probeLife())
    lines.append(await probeSecret())
    lines.append(await probeEnclave())
    lines.append(await probeFiles())
    lines.append(await probeBackground())

    let passed = lines.filter { $0.line.contains(" OK: ") }.count
    emit("PHONE ALL_DONE OK: \(passed)/\(lines.count)")
    let out = try Table(lines)
    cached = out
    return out
  }

  private func probeTables() -> ProbeLine {
    do {
      var b = TableBuilder<Order>(capacity: 4096)
      for i in 0..<4096 {
        try b.push(Order(
          price: Double(i % 97),
          quantity: Double(1 + (i % 13)),
          active: i % 3 != 0,
          name: "order-\(i)"
        ))
      }
      let tbl = b.finish()
      var sum = 0.0
      for row in tbl {
        if row.active { sum += row.price * row.quantity }
      }
      let kept = tbl.filter { $0.active && $0.price > 50.0 }.sorted { $0.name < $1.name }
      keptOrders = tbl
      let row0 = keptOrders![0]
      var ed = tbl.edit()
      try ed.set(0, Order(price: 100.0, quantity: 2.0, active: true, name: "edited"))
      let updated = ed.finish()
      let detachedRows: Rows<Order> = try {
        var tmp = TableBuilder<Order>(capacity: 1)
        try tmp.push(Order(price: 7.0, quantity: 3.0, active: true, name: "kept-row"))
        return tmp.finish().rows
      }()
      let ok = Int(sum) == 913039 && kept.count == 1288 && row0.name == "order-0"
        && updated[0].name == "edited" && detachedRows[0].name == "kept-row"
      return record(
        "tables",
        "rows=\(tbl.count) sum=\(Int(sum)) kept=\(kept.count) edited=\(updated[0].name) detached=\(detachedRows[0].name)",
        ok: ok
      )
    } catch {
      return record("tables", "\(error)", ok: false)
    }
  }

  private func probeConcurrent() async -> ProbeLine {
    let n = 12
    let fd = startLoopbackServer(port: 18422, count: n)
    guard fd >= 0 else {
      return record("concurrent", "failed to bind 127.0.0.1:18422", ok: false)
    }
    let t0 = ExactInstant.now()
    do {
      let okCount: Int = try await withThrowingTaskGroup(of: Bool.self) { group in
        for i in 0..<n {
          group.addTask {
            let reply = try await HTTP.get("http://127.0.0.1:18422/s/\(i)").send()
            let text = try reply.text()
            return reply.status == 200 && text == "ok"
          }
        }
        var c = 0
        for try await ok in group where ok { c += 1 }
        return c
      }
      let elapsedMs = t0.elapsedMilliseconds
      return record(
        "concurrent",
        "in_flight=\(n) ok=\(okCount)/\(n) elapsed=\(elapsedMs)ms",
        ok: okCount == n
      )
    } catch {
      return record("concurrent", "\(error)", ok: false)
    }
  }

  private func probePackage() -> ProbeLine {
    let text = phoneKitSummary()
    let ok = text == "bundle=swift-phone-kit cxx=611"
    return record("package", text, ok: ok)
  }

  private func probeFramework() -> ProbeLine {
    let digest = SHA256.hash(data: Data("exact-swift".utf8))
    let hexPrefix = digest.prefix(4).map { String(format: "%02x", $0) }.joined()
    var a: [Double] = [1.0, 2.0, 3.0, 4.0]
    var b: [Double] = [10.0, 20.0, 30.0, 40.0]
    var dot = 0.0
    vDSP_dotprD(&a, 1, &b, 1, &dot, 4)
    let osVer = ProcessInfo.processInfo.operatingSystemVersionString
    let uiColor = UIColor.systemBlue
    let plistKey = Bundle.main.object(forInfoDictionaryKey: "ExactPhoneCheckKey") as? String ?? ""
    let ok = !hexPrefix.isEmpty && dot == 300.0 && !osVer.isEmpty && !uiColor.description.isEmpty
      && plistKey == "swift-env-key-ok"
    return record("framework", "sha256=\(hexPrefix) vdsp=\(Int(dot)) plist=\(plistKey) os=\(osVer)", ok: ok)
  }

  private func probeTimers() async -> ProbeLine {
    do {
      let t0 = ExactInstant.now()
      try await sleep(milliseconds: 10)
      let sleptMs = t0.elapsedMilliseconds
      let iv = interval(milliseconds: 4)
      var ticks = 0
      for try await _ in iv {
        ticks += 1
        if ticks == 2 { break }
      }
      var timedOut = false
      do {
        _ = try await withTimeout(milliseconds: 5) {
          try await sleep(milliseconds: 5000)
          return true
        }
      } catch is ExactTimeoutError {
        timedOut = true
      }
      let r1 = randomBytes(32)
      let r2 = randomBytes(32)
      let now = nowMs()
      let ok = ticks == 2 && timedOut && r1.count == 32 && r1 != r2 && now > 1_600_000_000_000
      return record(
        "timers",
        "sleep=\(sleptMs)ms ticks=\(ticks) timeout=\(timedOut) rand=\(r1 != r2) now=\(now)",
        ok: ok
      )
    } catch {
      return record("timers", "\(error)", ok: false)
    }
  }

  private func probeLife() async -> ProbeLine {
    do {
      let st = Life.state()
      let stream = try Life.events()
      stream.stop()
      let bg = try await Life.beginBackgroundTask(name: "phone-check-flush")
      let rem = bg.remainingMs.map { "\($0)ms" } ?? "unlimited"
      bg.end()
      return record("life", "state=\(st) bgTask=ok remaining=\(rem)", ok: true)
    } catch {
      return record("life", "\(error)", ok: false)
    }
  }

  private func probeSecret() async -> ProbeLine {
    do {
      let payload = [UInt8](repeating: 0xA5, count: 80 * 1024)
      let opts = Secrets.Options(accessible: .whenUnlockedThisDeviceOnly)
      try await Secrets.write("phone_secret", bytes: payload, options: opts)
      let got = try await Secrets.read("phone_secret", options: opts)
      try await Secrets.delete("phone_secret", options: opts)
      let gone = try await Secrets.read("phone_secret", options: opts) == nil
      let ok = got == payload && gone
      return record("secret", "bytes=\(got?.count ?? 0) match=\(got == payload) deleted=\(gone)", ok: ok)
    } catch {
      return record("secret", "\(error)", ok: false)
    }
  }

  private func probeEnclave() async -> ProbeLine {
    do {
      let opts = Secrets.Keys.KeyOptions(accessible: .whenUnlockedThisDeviceOnly)
      let k1 = try await Secrets.Keys.make("enclave_key", options: opts)
      let k2 = try await Secrets.Keys.make("peer_key", options: opts)
      let sig = try await Secrets.Keys.sign("enclave_key", data: Array("exact-swift".utf8), options: opts)
      let s1 = try await Secrets.Keys.agree("enclave_key", peerPublicKey: k2.publicKey, options: opts)
      let s2 = try await Secrets.Keys.agree("peer_key", peerPublicKey: k1.publicKey, options: opts)
      try await Secrets.Keys.delete("enclave_key", options: opts)
      try await Secrets.Keys.delete("peer_key", options: opts)
      let ok = k1.publicKey.count == 65 && !sig.isEmpty && s1 == s2 && s1.count == 32
      return record(
        "enclave",
        "hw=\(k1.hardwareBacked) pub=\(k1.publicKey.count)B sig=\(sig.count)B ecdh=\(s1 == s2)",
        ok: ok
      )
    } catch {
      return record("enclave", "\(error)", ok: false)
    }
  }

  private func probeFiles() async -> ProbeLine {
    do {
      let dirs = try await Files.dirs()
      let asset = try await Files.assetString("probe.txt").trimmingCharacters(in: .whitespacesAndNewlines)
      let path = dirs.data + "/blocking-probe.txt"
      let written: String = try await ExactApp.blocking {
        try "blocking-ok".write(toFile: path, atomically: true, encoding: .utf8)
        return try String(contentsOfFile: path, encoding: .utf8)
      }
      try await Files.Private.write("auto-private.txt", string: "private-ok")
      let priv = try await Files.Private.readString("auto-private.txt") ?? ""
      try await Files.Private.remove("auto-private.txt")

      let watchDir = dirs.temp + "/watch-probe"
      try FileManager.default.createDirectory(atPath: watchDir, withIntermediateDirectories: true)
      let watcher = try await Files.watch(watchDir, recursive: false)
      let touch = watchDir + "/ping-\(nowMs()).txt"
      try await ExactApp.blocking {
        try "ping".write(toFile: touch, atomically: true, encoding: .utf8)
      }
      let sawEvent: Bool = (try? await withTimeout(milliseconds: 2000) {
        await watcher.next() != nil
      }) ?? false
      watcher.stop()
      let ok = asset == "exact-phone-check-asset-v1" && written == "blocking-ok"
        && priv == "private-ok" && sawEvent
      return record(
        "files",
        "asset=\(asset) blocking=\(written) private=\(priv) watch=\(sawEvent)",
        ok: ok
      )
    } catch {
      return record("files", "\(error)", ok: false)
    }
  }

  private func probeBackground() async -> ProbeLine {
    do {
      let avail = try await Background.availability()
      try await Background.register(
        "refresh",
        spec: Background.TaskSpec.refresh("bgRefresh", earliestMs: 15 * 60 * 1000, requiresNetwork: true)
      )
      try await Background.register(
        "process",
        spec: Background.TaskSpec.processing("bgProcess", earliestMs: 15 * 60 * 1000, requiresPower: true)
      )
      try await Background.request("refresh", spec: Background.RequestSpec(earliestMs: 1))
      return record("background", "lifetime=\(avail.lifetime) reason=\(avail.reason) registered=true", ok: true)
    } catch {
      return record("background", "\(error)", ok: false)
    }
  }
}

let exactApp = exactExport(App.self, "runAuto", "bgRefresh", "bgProcess", direct: "summarizeDirect")
"#;

#[test]
#[ignore = "builds standalone release Swift iOS app (dev.exact.appcode) in target/phone-check/ios and verifies all 11 checks on a fresh Simulator"]
fn swift_standalone_release_phone_check_on_ios_simulator() {
    let dir = tempfile::tempdir().expect("create tempdir");
    let root = dir.path().canonicalize().unwrap();
    let app = root.join("app");
    fs::create_dir_all(app.join("assets")).unwrap();
    fs::write(app.join("assets/probe.txt"), "exact-phone-check-asset-v1\n").unwrap();

    // Local SwiftPM package combining a resource bundle (`Bundle.module`) and a C++ target.
    let pkg = app.join("Packages/PhoneKit");
    fs::create_dir_all(pkg.join("Sources/PhoneCxx/include")).unwrap();
    fs::create_dir_all(pkg.join("Sources/PhoneKit/Assets")).unwrap();
    fs::write(
        pkg.join("Package.swift"),
        r#"// swift-tools-version: 6.0
import PackageDescription
let package = Package(
  name: "PhoneKit",
  platforms: [.iOS(.v16)],
  products: [.library(name: "PhoneKit", targets: ["PhoneKit"])],
  targets: [
    .target(name: "PhoneCxx", publicHeadersPath: "include"),
    .target(
      name: "PhoneKit",
      dependencies: ["PhoneCxx"],
      resources: [.copy("Assets")]
    )
  ]
)
"#,
    )
    .unwrap();
    fs::write(
        pkg.join("Sources/PhoneCxx/include/phone_cxx.h"),
        "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint phone_cxx_sum(void);\n#ifdef __cplusplus\n}\n#endif\n",
    )
    .unwrap();
    fs::write(
        pkg.join("Sources/PhoneCxx/phone_cxx.cpp"),
        "#include \"phone_cxx.h\"\n#include <vector>\nextern \"C\" int phone_cxx_sum(void) { std::vector<int> v = {600, 11}; return v[0] + v[1]; }\n",
    )
    .unwrap();
    fs::write(
        pkg.join("Sources/PhoneKit/Assets/tag.txt"),
        "swift-phone-kit\n",
    )
    .unwrap();
    fs::write(
        pkg.join("Sources/PhoneKit/PhoneKit.swift"),
        r#"import Foundation
import PhoneCxx

public func phoneKitSummary() -> String {
  let url = Bundle.module.url(forResource: "tag", withExtension: "txt", subdirectory: "Assets")!
  let tag = (try! String(contentsOf: url, encoding: .utf8)).trimmingCharacters(in: .whitespacesAndNewlines)
  return "bundle=\(tag) cxx=\(phone_cxx_sum())"
}
"#,
    )
    .unwrap();

    fs::write(app.join("app.json"), APP_JSON).unwrap();
    fs::write(app.join("app.contract"), CONTRACT).unwrap();
    fs::write(app.join("app.ts"), APP_TS).unwrap();
    fs::write(app.join("app.swift"), APP_SWIFT).unwrap();

    std::env::set_var("EXACT_PHONE_CHECK_SWIFT_KEY", "swift-env-key-ok");
    let product = build::build_simulator_app("phone-check-swift", &app.join("app.contract"))
        .expect("build standalone release iOS Simulator app for Swift");
    std::env::remove_var("EXACT_PHONE_CHECK_SWIFT_KEY");

    let dest_bundle = repo_root().join("target/phone-check/ios/PhoneCheckSwift.app");
    copy_bundle(&product.bundle, &dest_bundle);
    let plutil_status = std::process::Command::new("/usr/bin/plutil")
        .args(["-lint", "-s"])
        .arg(dest_bundle.join("Info.plist"))
        .status()
        .expect("run plutil -lint");
    assert!(plutil_status.success(), "Info.plist failed plutil -lint");
    eprintln!("staged release iOS bundle at {}", dest_bundle.display());

    let expected_checks = [
        "tables",
        "concurrent",
        "direct",
        "package",
        "framework",
        "timers",
        "life",
        "secret",
        "enclave",
        "files",
        "background",
    ];
    let results = automation::with_simulator("swift-phone-check", |device| {
        let mut results: BTreeMap<String, String> = BTreeMap::new();
        let install = Command::new("xcrun")
            .args([
                "simctl",
                "install",
                &device.id,
                dest_bundle.to_str().unwrap(),
            ])
            .output()
            .expect("simctl install");
        assert!(
            install.status.success(),
            "simctl install failed:\n{}",
            String::from_utf8_lossy(&install.stderr)
        );

        let mut child = Command::new("xcrun")
            .args([
                "simctl",
                "launch",
                "--console-pty",
                &device.id,
                "dev.exact.appcode",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("simctl launch dev.exact.appcode");

        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = mpsc::channel::<String>();
        let tx2 = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = tx2.send(line);
            }
        });

        let deadline = Instant::now() + Duration::from_secs(120);
        let mut all_lines = Vec::new();
        let mut done = false;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(line) => {
                    if let Some(pos) = line.find("PHONE ") {
                        let clean = line[pos..].trim().to_owned();
                        println!("{clean}");
                        let parts: Vec<&str> = clean.split_whitespace().collect();
                        if parts.len() >= 3 {
                            if parts[1] == "ALL_DONE" {
                                done = true;
                                break;
                            }
                            results.insert(parts[1].to_owned(), clean.clone());
                        }
                    }
                    all_lines.push(line);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let _ = Command::new("xcrun")
            .args(["simctl", "terminate", &device.id, "dev.exact.appcode"])
            .status();
        let _ = child.kill();
        let _ = child.wait();

        assert!(
            done,
            "did not observe PHONE ALL_DONE on Simulator; captured:\n{}",
            all_lines.join("\n")
        );
        results
    });

    for check in expected_checks {
        let line = results
            .get(check)
            .unwrap_or_else(|| panic!("missing PHONE {check} line; got: {results:?}"));
        assert!(
            line.starts_with(&format!("PHONE {check} OK:")),
            "check {check} failed on iOS Simulator: {line}"
        );
    }
}
