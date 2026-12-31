//! Builds standalone release iOS apps (`dev.exact.appcode`) written in Swift (`app.swift`) — both
//! for the iOS Simulator (`target/phone-check/ios/PhoneCheckSwift.app`) and unsigned for physical
//! iPhones (`--sdk device --unsigned --release`, `target/phone-check/ios-device/PhoneCheckSwift.app`)
//! — with direct functions (`Table`/record/`Void`/`String`/`DirectError`) called from `app.ts`, a
//! SwiftPM package (resources + C++), Apple system frameworks (`CryptoKit`, `Accelerate`, `UIKit`),
//! concurrent HTTP, 4,096-row tables, Step 5a services (`timers`, `life`, `secrets` + hardware keys,
//! `files` + `blocking` + `watch`, `background`), Step 5b networking (`http_stream`, `http_upload`,
//! `http_transfer`, `websocket`, `tcp_udp`), and Step 5c services (`packages`, `platform`,
//! `streams`, `refresh`). Verifies all 20 `PHONE <check> OK:` lines on a freshly created and
//! deleted iOS Simulator.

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
        fs::remove_dir_all(dst).expect("remove previous target/phone-check bundle");
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).expect("create target/phone-check dir");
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

type Price = {
  amount: number,
  currency: string,
}

type ProbeLine = {
  id: string,
  line: string,
}

component App:
  state streamIds: string[] = ["a", "bb"]
  resource directCheck = checkDirect(50) as shape string else empty()
  resource auto = runAuto(directCheck) as shape ProbeLine[] else empty()
  resource livePrice = streamPrice() as shape Price
  resource liveTicks = streamTicks() as shape number
  resource liveRows = streamRows() as shape Order[] else empty()
  resource liveBytes = streamBytes() as shape string else empty()
  resource liveCounts = streamCount(id) for id in streamIds as shape number
  resource liveSilent = streamSilent() as shape number
  resource streamsCheck = checkStreams(`${livePrice.amount}:${livePrice.currency}|${liveTicks}|${liveRows.length}|${liveBytes}|${liveCounts.join(",")}|${failed(liveSilent)}`) as shape string else empty()
  resource refreshVal = readRefresh() as shape string else empty()
  resource done = reportAllDone(auto.length, streamsCheck, refreshVal) as shape string else empty()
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
        text done
        for row in auto key=row.id:
          text row.line
"#;

const APP_TS: &str = r#"import { summarizeDirect, pingDirect, greetDirect, checkDirectErr } from "exact:app";
import { table } from "exact:table";

export function checkDirect(least: number): string {
  const orders = table.Order([
    { price: 20, quantity: 3, active: true, name: "cheap" },
    { price: 55, quantity: 2, active: true, name: "alpha" },
    { price: 80, quantity: 1, active: false, name: "off" },
    { price: 60, quantity: 3, active: true, name: "beta" },
  ]);
  const out = summarizeDirect(orders, least);
  const voidVal = pingDirect(3);
  const g1 = greetDirect("héllo");
  const g2 = greetDirect("");
  let caught = false;
  try {
    checkDirectErr(-1);
  } catch {
    caught = true;
  }
  if (
    out.amount !== 290 ||
    out.count !== 2 ||
    voidVal !== undefined ||
    g1 !== "hi:héllo" ||
    g2 !== "" ||
    !caught
  ) {
    return `WRONG: amount=${out.amount} count=${out.count} void=${typeof voidVal} g1=${g1} g2len=${g2.length} caught=${caught}`;
  }
  return `amount=${out.amount} count=${out.count} void=ok greet=${g1} err=${caught}`;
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
  "packages": ["@exact/device"],
  "grants": [
    "net.fetch http://127.0.0.1:18422",
    "net.websocket ws://127.0.0.1:18423",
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
import ExactPackages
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

func pingDirect(_ n: Double) {}

func greetDirect(_ name: String) -> String {
  name.isEmpty ? "" : "hi:\(name)"
}

func checkDirectErr(_ x: Double) throws {
  if x < 0.0 { throw DirectError(7) }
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

private func writeAll(_ fd: Int32, _ bytes: [UInt8]) {
  var off = 0
  while off < bytes.count {
    let n = bytes.withUnsafeBytes { raw -> Int in
      Darwin.write(fd, raw.baseAddress!.advanced(by: off), bytes.count - off)
    }
    if n <= 0 { break }
    off += n
  }
}

private func readExact(_ fd: Int32, _ count: Int) -> [UInt8]? {
  var out = [UInt8](repeating: 0, count: count)
  var off = 0
  while off < count {
    let n = out.withUnsafeMutableBytes { raw -> Int in
      Darwin.read(fd, raw.baseAddress!.advanced(by: off), count - off)
    }
    if n <= 0 { return nil }
    off += n
  }
  return out
}

private func readHttpRequest(_ fd: Int32) -> (path: String, headers: [String: String], body: [UInt8])? {
  var buf: [UInt8] = []
  var tmp = [UInt8](repeating: 0, count: 4096)
  var headerEnd: Int? = nil
  while headerEnd == nil {
    let n = Darwin.read(fd, &tmp, tmp.count)
    if n <= 0 { return nil }
    buf.append(contentsOf: tmp[0..<n])
    if buf.count >= 4 {
      for i in 0...(buf.count - 4) {
        if buf[i] == 13 && buf[i + 1] == 10 && buf[i + 2] == 13 && buf[i + 3] == 10 {
          headerEnd = i + 4
          break
        }
      }
    }
  }
  guard let hEnd = headerEnd else { return nil }
  let headStr = String(decoding: buf[0..<(hEnd - 4)], as: UTF8.self)
  let headLines = headStr.components(separatedBy: "\r\n")
  guard let firstLine = headLines.first else { return nil }
  let parts = firstLine.split(separator: " ")
  let path = parts.count >= 2 ? String(parts[1]) : "/"
  var headers: [String: String] = [:]
  for line in headLines.dropFirst() {
    if let colon = line.firstIndex(of: ":") {
      let k = line[..<colon].trimmingCharacters(in: .whitespaces).lowercased()
      let v = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
      headers[k] = v
    }
  }
  var body = Array(buf[hEnd...])
  if let te = headers["transfer-encoding"], te.lowercased().contains("chunked") {
    var decoded: [UInt8] = []
    var pos = 0
    func ensure(_ need: Int) -> Bool {
      while body.count < need {
        let n = Darwin.read(fd, &tmp, tmp.count)
        if n <= 0 { return false }
        body.append(contentsOf: tmp[0..<n])
      }
      return true
    }
    while true {
      var lineEnd: Int? = nil
      while lineEnd == nil {
        if body.count >= pos + 2 {
          for i in pos...(body.count - 2) {
            if body[i] == 13 && body[i + 1] == 10 {
              lineEnd = i
              break
            }
          }
        }
        if lineEnd == nil {
          let n = Darwin.read(fd, &tmp, tmp.count)
          if n <= 0 { break }
          body.append(contentsOf: tmp[0..<n])
        }
      }
      guard let le = lineEnd else { break }
      let hexStr = String(decoding: body[pos..<le], as: UTF8.self)
        .split(separator: ";").first.map(String.init)?
        .trimmingCharacters(in: .whitespaces) ?? "0"
      pos = le + 2
      let sz = Int(hexStr, radix: 16) ?? 0
      if sz == 0 { break }
      guard ensure(pos + sz + 2) else { break }
      decoded.append(contentsOf: body[pos..<(pos + sz)])
      pos += sz + 2
    }
    body = decoded
  } else if let clStr = headers["content-length"], let cl = Int(clStr), cl > 0 {
    while body.count < cl {
      let n = Darwin.read(fd, &tmp, tmp.count)
      if n <= 0 { break }
      body.append(contentsOf: tmp[0..<n])
    }
    if body.count > cl { body = Array(body[0..<cl]) }
  }
  return (path, headers, body)
}

/// Starts one persistent loopback HTTP/1.1 server on `127.0.0.1:port` serving all HTTP probes.
private func startLoopbackHttpServer(port: UInt16) -> Int32 {
  let fd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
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
      Darwin.bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
    }
  }
  guard bound == 0, Darwin.listen(fd, 64) == 0 else {
    Darwin.close(fd)
    return -1
  }
  Thread.detachNewThread {
    while true {
      var clientAddr = sockaddr()
      var clientLen = socklen_t(MemoryLayout<sockaddr>.size)
      let cfd = Darwin.accept(fd, &clientAddr, &clientLen)
      if cfd < 0 { break }
      Thread.detachNewThread {
        defer { Darwin.close(cfd) }
        guard let req = readHttpRequest(cfd) else { return }
        if req.path.hasPrefix("/s/") {
          usleep(10_000)
          writeAll(cfd, Array("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".utf8))
        } else if req.path == "/stream" {
          let head = "HTTP/1.1 200 OK\r\nX-Mode: chunked\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
          writeAll(cfd, Array(head.utf8))
          for part in ["alpha-", "beta-", "gamma"] {
            let chunk = "\(String(part.utf8.count, radix: 16))\r\n\(part)\r\n"
            writeAll(cfd, Array(chunk.utf8))
            usleep(5_000)
          }
          writeAll(cfd, Array("0\r\n\r\n".utf8))
        } else if req.path == "/stream-up" {
          let text = "stream-ok:" + String(decoding: req.body, as: UTF8.self)
          let reply = "HTTP/1.1 201 Created\r\nContent-Length: \(text.utf8.count)\r\nConnection: close\r\n\r\n\(text)"
          writeAll(cfd, Array(reply.utf8))
        } else if req.path == "/file-up" {
          let text = "file-ok:" + String(decoding: req.body, as: UTF8.self)
          let reply = "HTTP/1.1 200 OK\r\nContent-Length: \(text.utf8.count)\r\nConnection: close\r\n\r\n\(text)"
          writeAll(cfd, Array(reply.utf8))
        } else if req.path == "/range-up" {
          let text = "range-ok:" + String(decoding: req.body, as: UTF8.self)
          let reply = "HTTP/1.1 200 OK\r\nContent-Length: \(text.utf8.count)\r\nConnection: close\r\n\r\n\(text)"
          writeAll(cfd, Array(reply.utf8))
        } else if req.path == "/download" {
          let text = "saved-payload"
          let reply = "HTTP/1.1 200 OK\r\nContent-Length: \(text.utf8.count)\r\nConnection: close\r\n\r\n\(text)"
          writeAll(cfd, Array(reply.utf8))
        } else if req.path == "/archive.bin" {
          let text = "archive-bytes-phone"
          let reply = "HTTP/1.1 200 OK\r\nContent-Length: \(text.utf8.count)\r\nConnection: close\r\n\r\n\(text)"
          writeAll(cfd, Array(reply.utf8))
        } else {
          writeAll(cfd, Array("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".utf8))
        }
      }
    }
  }
  return fd
}

private func sendWsFrame(_ fd: Int32, opcode: UInt8, payload: [UInt8]) {
  var frame: [UInt8] = [0x80 | opcode]
  if payload.count < 126 {
    frame.append(UInt8(payload.count))
  } else {
    frame.append(126)
    frame.append(UInt8((payload.count >> 8) & 0xff))
    frame.append(UInt8(payload.count & 0xff))
  }
  frame.append(contentsOf: payload)
  writeAll(fd, frame)
}

private func readWsClientFrame(_ fd: Int32) -> (opcode: UInt8, payload: [UInt8])? {
  guard let hdr = readExact(fd, 2) else { return nil }
  let opcode = hdr[0] & 0x0f
  let masked = (hdr[1] & 0x80) != 0
  var len = Int(hdr[1] & 0x7f)
  if len == 126 {
    guard let ext = readExact(fd, 2) else { return nil }
    len = (Int(ext[0]) << 8) | Int(ext[1])
  }
  var mask = [UInt8](repeating: 0, count: 4)
  if masked {
    guard let m = readExact(fd, 4) else { return nil }
    mask = m
  }
  var payload = len == 0 ? [] : (readExact(fd, len) ?? [])
  if masked {
    for i in 0..<payload.count {
      payload[i] ^= mask[i & 3]
    }
  }
  return (opcode, payload)
}

/// Starts a one-shot RFC 6455 WebSocket server on `127.0.0.1:port`.
private func startLoopbackWsServer(port: UInt16) -> Int32 {
  let fd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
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
      Darwin.bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
    }
  }
  guard bound == 0, Darwin.listen(fd, 4) == 0 else {
    Darwin.close(fd)
    return -1
  }
  Thread.detachNewThread {
    defer { Darwin.close(fd) }
    var peer = sockaddr()
    var peerLen = socklen_t(MemoryLayout<sockaddr>.size)
    let cfd = Darwin.accept(fd, &peer, &peerLen)
    guard cfd >= 0 else { return }
    defer { Darwin.close(cfd) }
    guard let req = readHttpRequest(cfd), let key = req.headers["sec-websocket-key"] else { return }
    let digest = Insecure.SHA1.hash(data: Data((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").utf8))
    let accept = Data(digest).base64EncodedString()
    let resp = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: \(accept)\r\nSec-WebSocket-Protocol: chat.v1\r\n\r\n"
    writeAll(cfd, Array(resp.utf8))
    sendWsFrame(cfd, opcode: 0x1, payload: Array("hi-1".utf8))
    if let msg = readWsClientFrame(cfd), msg.opcode == 0x1 {
      let echo = Array("echo:".utf8) + msg.payload
      sendWsFrame(cfd, opcode: 0x1, payload: echo)
    }
    if let closeFrame = readWsClientFrame(cfd), closeFrame.opcode == 0x8 {
      sendWsFrame(cfd, opcode: 0x8, payload: closeFrame.payload)
    }
  }
  return fd
}

private final class ReplyBox: @unchecked Sendable {
  private let lock = NSLock()
  private var value = ""
  func set(_ text: String) {
    lock.lock()
    value = text
    lock.unlock()
  }
  func get() -> String {
    lock.lock()
    let out = value
    lock.unlock()
    return out
  }
}

final class App {
  private var cached: Table<ProbeLine>?
  private var keptOrders: Table<Order>?
  private var priceFeed: ExactApp.Stream<Price>?
  private var httpServerFd: Int32 = -1
  private var refreshCount: Int = 1
  private var autoPassedCount: Int = 0
  private var reportedStreams = false
  private var reportedRefresh = false
  private var reportedAllDone = false

  func bgRefresh() async throws -> String {
    try await Files.Private.write("bg-log.txt", string: "refresh@\(nowMs())")
    return "bg-refresh-ok"
  }

  func bgProcess() async throws -> String {
    try await Files.Private.write("bg-log.txt", string: "process@\(nowMs())")
    return "bg-process-ok"
  }

  func streamPrice(_ out: ExactApp.Stream<Price>) async throws {
    try await out.send(Price(amount: 10.0, currency: "USD"))
    try await sleep(milliseconds: 5)
    try await out.send(Price(amount: 30.0, currency: "USD"))
    priceFeed = out
  }

  func streamTicks(_ out: EveryStream<Double>) async throws {
    for n in 1...5 {
      try await out.send(Double(n))
    }
    out.close()
  }

  func streamRows(_ out: ExactApp.Stream<Table<Order>>) async throws {
    var b = TableBuilder<Order>(capacity: 2)
    try b.push(Order(price: 10.0, quantity: 1.0, active: true, name: "alpha"))
    try b.push(Order(price: 20.0, quantity: 2.0, active: true, name: "beta"))
    try await out.send(b.finish())
    out.close()
  }

  func streamBytes(_ out: ExactApp.Stream<Bytes>) async throws {
    try await out.send(Bytes("stream-bytes-ok"))
    out.close()
  }

  func streamCount(_ id: String, _ out: EveryStream<Double>) async throws {
    for n in 1...(id.count + 2) {
      try await out.send(Double(n))
    }
  }

  func streamSilent(_ out: ExactApp.Stream<Double>) async throws {}

  func checkStreams(_ summary: String) -> String {
    if summary == "30:USD|5|2|c3RyZWFtLWJ5dGVzLW9r|3,4|true" {
      if !reportedStreams {
        reportedStreams = true
        _ = record("streams", summary, ok: true)
      }
      return "ok"
    }
    return ""
  }

  func readRefresh() -> String {
    if refreshCount >= 2 && !reportedRefresh {
      reportedRefresh = true
      _ = record("refresh", "count=\(refreshCount)", ok: true)
    }
    return "count:\(refreshCount)"
  }

  func reportAllDone(_ autoLen: Double, _ streamsStatus: String, _ refreshStatus: String) -> String {
    if Int(autoLen) == 18 && streamsStatus == "ok" && refreshStatus == "count:2" {
      if !reportedAllDone {
        reportedAllDone = true
        let totalPassed = autoPassedCount + 2
        emit("PHONE ALL_DONE OK: \(totalPassed)/20")
      }
      return "done"
    }
    return "running"
  }

  func runAuto(_ directCheck: String) async throws -> Table<ProbeLine> {
    if directCheck.isEmpty {
      return Table<ProbeLine>()
    }
    if let existing = cached {
      return existing
    }
    if httpServerFd < 0 {
      httpServerFd = startLoopbackHttpServer(port: 18422)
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
    lines.append(await probeHttpStream())
    lines.append(await probeHttpUpload())
    lines.append(await probeHttpTransfer())
    lines.append(await probeWebSocket())
    lines.append(await probeTcpUdp())
    lines.append(await probePackages())
    lines.append(await probePlatform())

    autoPassedCount = lines.filter { $0.line.contains(" OK: ") }.count

    // Trigger refresh from a background OS thread using Refresher.
    refreshCount = 2
    if let handle = try? refresher() {
      Thread.detachNewThread {
        usleep(10_000)
        handle.refresh("readRefresh")
      }
    }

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
    guard httpServerFd >= 0 else {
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

  private func probeHttpStream() async -> ProbeLine {
    do {
      let reply = try await HTTP.get("http://127.0.0.1:18422/stream").open()
      let mode = reply.header("x-mode") ?? ""
      var body = ""
      var chunks = 0
      for try await part in reply {
        chunks += 1
        body += String(decoding: part, as: UTF8.self)
      }
      let ok = reply.status == 200 && mode == "chunked" && body == "alpha-beta-gamma" && chunks >= 1
      return record("http_stream", "status=\(reply.status) mode=\(mode) chunks=\(chunks) body=\(body)", ok: ok)
    } catch {
      return record("http_stream", "\(error)", ok: false)
    }
  }

  private func probeHttpUpload() async -> ProbeLine {
    do {
      let dirs = try await Files.dirs()
      let (tx, body) = HTTP.bodyChannel()
      try spawn {
        try? await tx.send("{\"part\":\"A-")
        try? await tx.send("B\"}")
        tx.close()
      }
      var progressEvents = 0
      let r1 = try await HTTP.post("http://127.0.0.1:18422/stream-up")
        .bodyStream(body)
        .onProgress { _ in progressEvents += 1 }
        .send()
      let t1 = try r1.text()

      let upPath = dirs.data + "/phone-up.txt"
      try await ExactApp.blocking {
        try "{\"v\":123456}".write(toFile: upPath, atomically: true, encoding: .utf8)
      }
      let r2 = try await HTTP.put("http://127.0.0.1:18422/file-up").bodyFile(upPath).send()
      let t2 = try r2.text()

      let r3 = try await HTTP.put("http://127.0.0.1:18422/range-up")
        .bodyFileRange(upPath, start: 5, length: 6)
        .send()
      let t3 = try r3.text()

      let dlPath = dirs.data + "/phone-saved.txt"
      let saved = try await HTTP.get("http://127.0.0.1:18422/download").saveToFile(dlPath)
      let dlText: String = try await ExactApp.blocking {
        try String(contentsOfFile: dlPath, encoding: .utf8)
      }
      let ok = r1.status == 201 && t1 == "stream-ok:{\"part\":\"A-B\"}"
        && r2.status == 200 && t2 == "file-ok:{\"v\":123456}"
        && r3.status == 200 && t3 == "range-ok:123456"
        && saved.status == 200 && saved.bytesWritten == 13 && dlText == "saved-payload"
      return record(
        "http_upload",
        "stream=\(r1.status) file=\(t2) range=\(t3) saved=\(saved.bytesWritten)B progress=\(progressEvents)",
        ok: ok
      )
    } catch {
      return record("http_upload", "\(error)", ok: false)
    }
  }

  private func probeHttpTransfer() async -> ProbeLine {
    do {
      let dirs = try await Files.dirs()
      let dest = dirs.data + "/bg-archive.bin"
      let events = try HTTP.transferEvents()
      let info = try await HTTP.backgroundDownload("http://127.0.0.1:18422/archive.bin", to: dest)
        .id("bg-phone-1")
        .start()
      var finalStatus: UInt16 = info.status ?? 0
      var finalBytes: UInt64 = info.bytesDone
      if info.state != .completed {
        let done: (UInt16, UInt64) = try await withTimeout(milliseconds: 20_000) {
          for await ev in events {
            switch ev {
            case .completed(let id, let status, let bytesDone, _, _) where id == "bg-phone-1":
              return (status, bytesDone)
            case .failed(let id, let err) where id == "bg-phone-1":
              throw ExactError.code("E_TRANSFER", err)
            default:
              break
            }
          }
          throw ExactError.code("E_TRANSFER", "transfer stream closed")
        }
        finalStatus = done.0
        finalBytes = done.1
      }
      events.cancel()
      let listed = try await HTTP.backgroundTransfers()
      let hasBg = listed.contains { $0.id == "bg-phone-1" }
      let content: String = try await ExactApp.blocking {
        try String(contentsOfFile: dest, encoding: .utf8)
      }
      let forgot = try await HTTP.forgetBackgroundTransfer("bg-phone-1")
      let ok = finalStatus == 200 && finalBytes == 19 && hasBg && content == "archive-bytes-phone" && forgot
      return record(
        "http_transfer",
        "id=bg-phone-1 status=\(finalStatus) bytes=\(finalBytes) body=\(content) forgot=\(forgot)",
        ok: ok
      )
    } catch {
      return record("http_transfer", "\(error)", ok: false)
    }
  }

  private func probeWebSocket() async -> ProbeLine {
    let wsFd = startLoopbackWsServer(port: 18423)
    guard wsFd >= 0 else {
      return record("websocket", "failed to bind 127.0.0.1:18423", ok: false)
    }
    do {
      let sock = try await Socket.connect("ws://127.0.0.1:18423/live")
        .protocol("chat.v1")
        .open()
      let proto = sock.protocol
      let (tx, rx) = sock.split()
      guard case .text(let first) = try await rx.recv() else {
        return record("websocket", "missing opening frame", ok: false)
      }
      try await tx.sendText("ping-from-app")
      guard case .text(let second) = try await rx.recv() else {
        return record("websocket", "missing echo frame", ok: false)
      }
      let closed = try await tx.close(code: 4001, reason: "done")
      let ok = proto == "chat.v1" && first == "hi-1" && second == "echo:ping-from-app"
        && closed.code == 4001 && closed.reason == "done" && closed.clean
      return record(
        "websocket",
        "proto=\(proto) first=\(first) second=\(second) close=\(closed.code):\(closed.reason):clean=\(closed.clean)",
        ok: ok
      )
    } catch {
      return record("websocket", "\(error)", ok: false)
    }
  }

  private func probeTcpUdp() async -> ProbeLine {
    do {
      let tcp: String = try await blocking {
        let lfd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        guard lfd >= 0 else { throw ExactError.code("E_TCP", "socket failed") }
        var yes: Int32 = 1
        setsockopt(lfd, SOL_SOCKET, SO_REUSEADDR, &yes, socklen_t(MemoryLayout<Int32>.size))
        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = 0
        addr.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
        let b = withUnsafePointer(to: &addr) {
          $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            Darwin.bind(lfd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
          }
        }
        var boundAddr = sockaddr_in()
        var boundLen = socklen_t(MemoryLayout<sockaddr_in>.size)
        let gn = withUnsafeMutablePointer(to: &boundAddr) {
          $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            Darwin.getsockname(lfd, $0, &boundLen)
          }
        }
        guard b == 0, Darwin.listen(lfd, 2) == 0, gn == 0 else {
          Darwin.close(lfd)
          throw ExactError.code("E_TCP", "listen failed")
        }
        let box = ReplyBox()
        let done = DispatchSemaphore(value: 0)
        Thread.detachNewThread {
          defer {
            Darwin.close(lfd)
            done.signal()
          }
          var p = sockaddr()
          var pl = socklen_t(MemoryLayout<sockaddr>.size)
          let c = Darwin.accept(lfd, &p, &pl)
          guard c >= 0 else { return }
          defer { Darwin.close(c) }
          var buf = [UInt8](repeating: 0, count: 64)
          let n = Darwin.read(c, &buf, buf.count)
          if n > 0 {
            let reply = Array("echo:".utf8) + buf[0..<n]
            writeAll(c, reply)
            box.set(String(decoding: reply, as: UTF8.self))
          }
        }
        let cfd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        defer { if cfd >= 0 { Darwin.close(cfd) } }
        let conn = withUnsafePointer(to: &boundAddr) {
          $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            Darwin.connect(cfd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
          }
        }
        guard conn == 0 else { throw ExactError.code("E_TCP", "connect failed") }
        writeAll(cfd, Array("hello-tcp".utf8))
        var buf = [UInt8](repeating: 0, count: 64)
        let rn = Darwin.read(cfd, &buf, buf.count)
        done.wait()
        let got = rn > 0 ? String(decoding: buf[0..<rn], as: UTF8.self) : ""
        return got == box.get() ? got : "mismatch"
      }
      let udp: String = try await blocking {
        let srv = Darwin.socket(AF_INET, SOCK_DGRAM, 0)
        let cli = Darwin.socket(AF_INET, SOCK_DGRAM, 0)
        defer {
          if srv >= 0 { Darwin.close(srv) }
          if cli >= 0 { Darwin.close(cli) }
        }
        var sa = sockaddr_in()
        sa.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        sa.sin_family = sa_family_t(AF_INET)
        sa.sin_port = 0
        sa.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
        _ = withUnsafePointer(to: &sa) {
          $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            Darwin.bind(srv, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
          }
        }
        var sl = socklen_t(MemoryLayout<sockaddr_in>.size)
        _ = withUnsafeMutablePointer(to: &sa) {
          $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            Darwin.getsockname(srv, $0, &sl)
          }
        }
        var ca = sockaddr_in()
        ca.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        ca.sin_family = sa_family_t(AF_INET)
        ca.sin_port = 0
        ca.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
        _ = withUnsafePointer(to: &ca) {
          $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            Darwin.bind(cli, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
          }
        }
        let msg = Array("hello-udp".utf8)
        _ = msg.withUnsafeBytes { raw in
          withUnsafePointer(to: &sa) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
              Darwin.sendto(cli, raw.baseAddress, raw.count, 0, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
          }
        }
        var buf = [UInt8](repeating: 0, count: 64)
        var peer = sockaddr()
        var peerLen = socklen_t(MemoryLayout<sockaddr>.size)
        let n = Darwin.recvfrom(srv, &buf, buf.count, 0, &peer, &peerLen)
        let out = Array("udp:".utf8) + buf[0..<max(0, n)]
        _ = out.withUnsafeBytes { raw in
          Darwin.sendto(srv, raw.baseAddress, raw.count, 0, &peer, peerLen)
        }
        let rn = Darwin.recvfrom(cli, &buf, buf.count, 0, nil, nil)
        return rn > 0 ? String(decoding: buf[0..<rn], as: UTF8.self) : ""
      }
      let ok = tcp == "echo:hello-tcp" && udp == "udp:hello-udp"
      return record("tcp_udp", "tcp=\(tcp) udp=\(udp)", ok: ok)
    } catch {
      return record("tcp_udp", "\(error)", ok: false)
    }
  }

  private func probePackages() async -> ProbeLine {
    do {
      async let infoTask = ExactPackages.Device.getInfo()
      async let netTask = ExactPackages.Device.getNetwork()
      let (info, net) = try await (infoTask, netTask)
      let ok = !info.os.isEmpty && !info.arch.isEmpty && info.logicalCpus >= 1.0
        && !net.connection.rawValue.isEmpty
      return record(
        "packages",
        "os=\(info.os) arch=\(info.arch) cpus=\(Int(info.logicalCpus)) net=\(net.connection.rawValue)",
        ok: ok
      )
    } catch {
      return record("packages", "\(error)", ok: false)
    }
  }

  private func probePlatform() async -> ProbeLine {
    do {
      let summary: (Bool, String) = try await Platform.mainThread { handles in
        let onMain = Thread.isMainThread
        let isIos = handles.kind == .ios
        let hasWin = handles.window != nil
        let hasVc = handles.viewController != nil
        let hasScene = handles.windowScene != nil
        let ok = onMain && isIos && hasWin && hasVc && hasScene
        return (ok, "main=\(onMain) kind=\(handles.kind) win=\(hasWin) vc=\(hasVc) scene=\(hasScene)")
      }
      return record("platform", summary.1, ok: summary.0)
    } catch {
      return record("platform", "\(error)", ok: false)
    }
  }
}

let exactApp = exactExport(
  App.self,
  "runAuto",
  "bgRefresh",
  "bgProcess",
  "streamPrice",
  "streamTicks",
  "streamRows",
  "streamBytes",
  "streamCount",
  "streamSilent",
  "checkStreams",
  "readRefresh",
  "reportAllDone",
  direct: "summarizeDirect",
  "pingDirect",
  "greetDirect",
  "checkDirectErr"
)
"#;

#[test]
#[ignore = "builds standalone release Swift iOS apps (Simulator + unsigned device) in target/phone-check/ and verifies all 20 checks on a fresh Simulator"]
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
    let sim_product = build::build_simulator_app("phone-check-swift", &app.join("app.contract"))
        .expect("build standalone release iOS Simulator app for Swift");
    let dev_product = build::build_path(
        build::Options {
            simulator: false,
            development: false,
            reference: false,
        },
        "phone-check-swift-device",
        &app.join("app.contract"),
        true,
    )
    .expect("build standalone unsigned release iOS device app for Swift");
    std::env::remove_var("EXACT_PHONE_CHECK_SWIFT_KEY");

    let dest_sim = repo_root().join("target/phone-check/ios/PhoneCheckSwift.app");
    copy_bundle(&sim_product.bundle, &dest_sim);
    let plutil_sim = Command::new("/usr/bin/plutil")
        .args(["-lint", "-s"])
        .arg(dest_sim.join("Info.plist"))
        .status()
        .expect("run plutil -lint (simulator)");
    assert!(plutil_sim.success(), "Simulator Info.plist failed plutil");
    eprintln!(
        "staged release iOS Simulator bundle at {}",
        dest_sim.display()
    );

    let dest_dev = repo_root().join("target/phone-check/ios-device/PhoneCheckSwift.app");
    copy_bundle(&dev_product.bundle, &dest_dev);
    if let Some(ent) = dev_product
        .bundle
        .parent()
        .map(|p| p.join("entitlements.plist"))
        .filter(|p| p.is_file())
    {
        fs::copy(
            &ent,
            repo_root().join("target/phone-check/ios-device/entitlements.plist"),
        )
        .expect("copy device entitlements.plist");
    }
    let plutil_dev = Command::new("/usr/bin/plutil")
        .args(["-lint", "-s"])
        .arg(dest_dev.join("Info.plist"))
        .status()
        .expect("run plutil -lint (device)");
    assert!(plutil_dev.success(), "Device Info.plist failed plutil");
    let exec_name = dev_product
        .executable
        .file_name()
        .expect("device executable filename");
    let otool = Command::new("xcrun")
        .args(["otool", "-l"])
        .arg(dest_dev.join(exec_name))
        .output()
        .expect("otool -l device binary");
    let otool_text = String::from_utf8_lossy(&otool.stdout);
    assert!(
        otool.status.success()
            && (otool_text.contains("platform 2") || otool_text.contains("platform IOS")),
        "expected iOS device platform (2/IOS) in {}:\n{otool_text}",
        dest_dev.display()
    );
    eprintln!(
        "staged unsigned release iOS Device bundle at {} ({} bytes)",
        dest_dev.display(),
        dev_product.executable_bytes
    );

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
        "http_stream",
        "http_upload",
        "http_transfer",
        "websocket",
        "tcp_udp",
        "packages",
        "platform",
        "streams",
        "refresh",
    ];
    let results = automation::with_simulator("swift-phone-check", |device| {
        let mut results: BTreeMap<String, String> = BTreeMap::new();
        let install = Command::new("xcrun")
            .args(["simctl", "install", &device.id, dest_sim.to_str().unwrap()])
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
