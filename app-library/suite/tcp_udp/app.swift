import Darwin
import ExactApp
import Foundation

final class NetApp {
  func netOp(_ op: String) async throws -> String {
    switch op {
    case "tcp":
      return try await runTcp()
    case "udp":
      return try await runUdp()
    case "life":
      switch Life.state() {
      case .foreground: return "foreground"
      case .background: return "background"
      }
    default:
      throw ExactError.code("E_BAD_OP", op)
    }
  }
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

private func runTcp() async throws -> String {
  try await blocking {
    let lfd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
    guard lfd >= 0 else { throw ExactError.code("E_TCP", "socket failed") }
    var yes: Int32 = 1
    setsockopt(lfd, SOL_SOCKET, SO_REUSEADDR, &yes, socklen_t(MemoryLayout<Int32>.size))
    var addr = sockaddr_in()
    addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    addr.sin_family = sa_family_t(AF_INET)
    addr.sin_port = 0
    addr.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
    let bound = withUnsafePointer(to: &addr) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
        Darwin.bind(lfd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
      }
    }
    guard bound == 0, Darwin.listen(lfd, 4) == 0 else {
      Darwin.close(lfd)
      throw ExactError.code("E_TCP", "bind/listen failed")
    }
    var boundAddr = sockaddr_in()
    var boundLen = socklen_t(MemoryLayout<sockaddr_in>.size)
    let gotName = withUnsafeMutablePointer(to: &boundAddr) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
        Darwin.getsockname(lfd, $0, &boundLen)
      }
    }
    guard gotName == 0 else {
      Darwin.close(lfd)
      throw ExactError.code("E_TCP", "getsockname failed")
    }

    let servedBox = ReplyBox()
    let done = DispatchSemaphore(value: 0)
    Thread.detachNewThread {
      defer {
        Darwin.close(lfd)
        done.signal()
      }
      var peer = sockaddr()
      var peerLen = socklen_t(MemoryLayout<sockaddr>.size)
      let cfd = Darwin.accept(lfd, &peer, &peerLen)
      guard cfd >= 0 else { return }
      defer { Darwin.close(cfd) }
      var buf = [UInt8](repeating: 0, count: 64)
      let n = Darwin.read(cfd, &buf, buf.count)
      if n > 0 {
        let reply = Array("echo:".utf8) + buf[0..<n]
        _ = reply.withUnsafeBytes { Darwin.write(cfd, $0.baseAddress, $0.count) }
        servedBox.set(String(decoding: reply, as: UTF8.self))
      }
    }

    let cfd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
    guard cfd >= 0 else {
      throw ExactError.code("E_TCP", "client socket failed")
    }
    defer { Darwin.close(cfd) }
    let connected = withUnsafePointer(to: &boundAddr) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
        Darwin.connect(cfd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
      }
    }
    guard connected == 0 else {
      throw ExactError.code("E_TCP", "connect failed")
    }
    let msg = Array("hello-tcp".utf8)
    _ = msg.withUnsafeBytes { Darwin.write(cfd, $0.baseAddress, $0.count) }
    var buf = [UInt8](repeating: 0, count: 64)
    let rn = Darwin.read(cfd, &buf, buf.count)
    done.wait()
    guard rn > 0 else { throw ExactError.code("E_TCP", "client read failed") }
    let clientReply = String(decoding: buf[0..<rn], as: UTF8.self)
    guard servedBox.get() == clientReply else {
      throw ExactError.code("E_TCP", "server/client mismatch")
    }
    return clientReply
  }
}

private func runUdp() async throws -> String {
  try await blocking {
    let srv = Darwin.socket(AF_INET, SOCK_DGRAM, 0)
    let cli = Darwin.socket(AF_INET, SOCK_DGRAM, 0)
    guard srv >= 0, cli >= 0 else {
      if srv >= 0 { Darwin.close(srv) }
      if cli >= 0 { Darwin.close(cli) }
      throw ExactError.code("E_UDP", "socket failed")
    }
    defer {
      Darwin.close(srv)
      Darwin.close(cli)
    }

    var srvAddr = sockaddr_in()
    srvAddr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    srvAddr.sin_family = sa_family_t(AF_INET)
    srvAddr.sin_port = 0
    srvAddr.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
    let srvBound = withUnsafePointer(to: &srvAddr) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
        Darwin.bind(srv, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
      }
    }
    var srvLen = socklen_t(MemoryLayout<sockaddr_in>.size)
    let gotSrv = withUnsafeMutablePointer(to: &srvAddr) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
        Darwin.getsockname(srv, $0, &srvLen)
      }
    }
    guard srvBound == 0, gotSrv == 0 else {
      throw ExactError.code("E_UDP", "server bind failed")
    }

    var cliAddr = sockaddr_in()
    cliAddr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    cliAddr.sin_family = sa_family_t(AF_INET)
    cliAddr.sin_port = 0
    cliAddr.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
    let cliBound = withUnsafePointer(to: &cliAddr) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
        Darwin.bind(cli, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
      }
    }
    guard cliBound == 0 else {
      throw ExactError.code("E_UDP", "client bind failed")
    }

    let payload = Array("hello-udp".utf8)
    let sent = payload.withUnsafeBytes { raw in
      withUnsafePointer(to: &srvAddr) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
          Darwin.sendto(
            cli, raw.baseAddress, raw.count, 0, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
        }
      }
    }
    guard sent == payload.count else { throw ExactError.code("E_UDP", "sendto failed") }

    var buf = [UInt8](repeating: 0, count: 64)
    var peer = sockaddr()
    var peerLen = socklen_t(MemoryLayout<sockaddr>.size)
    let n = Darwin.recvfrom(srv, &buf, buf.count, 0, &peer, &peerLen)
    guard n > 0 else { throw ExactError.code("E_UDP", "server recvfrom failed") }

    let out = Array("udp:".utf8) + buf[0..<n]
    let sentBack = out.withUnsafeBytes { raw in
      Darwin.sendto(srv, raw.baseAddress, raw.count, 0, &peer, peerLen)
    }
    guard sentBack == out.count else { throw ExactError.code("E_UDP", "reply sendto failed") }

    let rn = Darwin.recvfrom(cli, &buf, buf.count, 0, nil, nil)
    guard rn > 0 else { throw ExactError.code("E_UDP", "client recvfrom failed") }
    return String(decoding: buf[0..<rn], as: UTF8.self)
  }
}

let exactApp = exactExport(NetApp.self, "netOp")
