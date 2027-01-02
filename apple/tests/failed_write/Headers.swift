import Foundation

let seal = LentBytes(String(repeating: "a", count: 32))
func exact_origin_header_seal(_ raw: UnsafeMutableRawPointer, _ n: UnsafeMutablePointer<Int>)
  -> UnsafePointer<UInt8>?
{
  seal.lend(n)
}

@main struct HeaderTest {
  static func main() {
    let prefix = String(repeating: "a", count: 32)
    let other = LocalServer { peer, _ in
      LocalServer.reply(peer)
      return false
    }
    let api = LocalServer { peer, request in
      if request.path == "/redirect" {
        LocalServer.reply(peer, status: 307, headers: "Location: \(other.origin)/other\r\n")
      } else if request.path == "/escaped" {
        LocalServer.reply(peer, body: #"{"reply":["Bearer echo\/value"]}"#)
      } else if request.path == "/error" {
        LocalServer.reply(peer, status: 400, body: #"{"error":"echo\u002fvalue"}"#)
      } else if request.path == "/echo" {
        LocalServer.reply(peer, headers: "X-Reply: echo-test-value\r\n")
      } else {
        LocalServer.reply(peer, headers: "Cache-Control: max-age=300\r\n")
      }
      return false
    }
    let boundary = CarrierBoundary()
    let owner = DispatchQueue(label: "collection")
    let carrier = URLCarrier(queue: owner)
    carrier.attach(session: Unmanaged.passUnretained(boundary).toOpaque(), changed: {})
    let keychain = TestKeychain()
    var address = "https://chat.example.com"
    var handle = prefix + "chat.session"
    func start(_ method: String, _ path: String, released: (() -> Void)? = nil) -> UInt64 {
      let call = CarrierCall(address + path, method, Data())
      call.kept = method == "POST"
      call.reader = Unmanaged.passUnretained(keychain).toOpaque()
      call.destination = api.origin + path
      call.headers = [(LentBytes("Authorization"), LentBytes("Bearer \u{1}\(handle)\u{1}"))]
      call.released = released
      let raw = Unmanaged.passRetained(call).toOpaque()
      let ticket = exact_carrier_ticket(raw)
      owner.sync {
        boundary.next = raw
        carrier.pump()
      }
      return ticket
    }
    func send(_ method: String, _ path: String, _ value: String?) -> CarrierAnswer {
      keychain.value = value.map(LentBytes.init)
      _ = start(method, path)
      precondition(boundary.done.wait(timeout: .now() + 10) == .success)
      return boundary.answer
    }
    for (origin, token) in [
      ("http://chat.example.com", handle),
      ("https://chat.example.com:444", handle),
      ("https://other.example.com", handle),
      (address, String(repeating: "b", count: 32) + "chat.session"),
      (address, prefix + "other"),
    ] {
      address = origin
      handle = token
      let answer = send("GET", "/invalid", "first-test-value")
      if !answer.message.contains("did not seal") || keychain.opens != 0 {
        print(token.hasSuffix("other") ? "name" : "seal")
        exit(1)
      }
      precondition(api.requests.isEmpty)
    }
    handle = prefix + "chat.session"
    precondition(send("GET", "/absent", nil).kind == 1)
    // Close waits for the request to arrive, so a close before the task starts never sees it.
    var closedAfterStart = false
    keychain.closing = {
      for _ in 0..<500 where api.requests.isEmpty { usleep(10_000) }
      closedAfterStart = !api.requests.isEmpty
    }
    let first = send("GET", "/me", "first-test-value")
    if !closedAfterStart {
      print("lease")
      exit(1)
    }
    keychain.closing = nil
    precondition(first.status == 200)
    precondition(api.requests.first?.headers["authorization"] == "Bearer first-test-value")
    precondition(send("GET", "/me", "second-test-value").status == 200)
    precondition(api.requests.last?.headers["authorization"] == "Bearer second-test-value")
    precondition(send("GET", "/me", nil).kind == 1 && api.requests.count == 2)
    if send("POST", "/redirect", "first-test-value").kind != 1 || !other.requests.isEmpty {
      print("redirect")
      exit(1)
    }
    let absent = send("POST", "/messages", nil)
    precondition(absent.kind == 4 && absent.message.contains("is absent"))
    if send("GET", "/echo", "echo-test-value").kind != 1 {
      print("echo")
      exit(1)
    }
    let escaped = send("GET", "/escaped", "echo/value")
    let error = send("GET", "/error", "echo/value")
    let empty = send("GET", "/empty", "")
    if escaped.kind != 1 || error.kind != 1 || empty.kind != 1 {
      print("escaped=\(escaped.kind) error=\(error.kind) empty=\(empty.kind)")
      exit(1)
    }
    precondition(!String(describing: carrier.released).contains("test-value"))
    for close in [false, true] {
      let waiting = DispatchSemaphore(value: 0)
      let resume = DispatchSemaphore(value: 0)
      let released = DispatchSemaphore(value: 0)
      keychain.block = {
        waiting.signal()
        resume.wait()
      }
      let ticket = start("GET", "/cancel") { released.signal() }
      precondition(waiting.wait(timeout: .now() + 10) == .success)
      owner.sync {
        if close {
          carrier.close()
        } else {
          boundary.cancel = ticket
          carrier.pump()
        }
      }
      resume.signal()
      precondition(released.wait(timeout: .now() + 10) == .success)
    }
    precondition(api.requests.count == 6)
    precondition(keychain.closed.wait(timeout: .now() + 10) == .success)
    precondition(keychain.opens == 12 && keychain.closes == 12)
    api.close()
    other.close()
  }
}

func headerOrigins() -> [(String, String)] { [("chat.session", "https://chat.example.com")] }

final class TestKeychain {
  var opens = 0
  let closed = DispatchSemaphore(value: 0)
  var closes = 0
  var value: LentBytes?
  var block: (() -> Void)?
  var closing: (() -> Void)?
}
func exact_header_open(_ app: String, _ reader: UnsafeMutableRawPointer?)
  -> UnsafeMutableRawPointer?
{
  precondition(app == "example.rooms")
  Unmanaged<TestKeychain>.fromOpaque(reader!).takeUnretainedValue().opens += 1
  return reader
}
func exact_header_read(
  _ reader: UnsafeMutableRawPointer, _ name: String, _ n: UnsafeMutablePointer<Int>
) -> UnsafePointer<UInt8>? {
  precondition(!name.isEmpty)
  let store = Unmanaged<TestKeychain>.fromOpaque(reader).takeUnretainedValue()
  store.block?()
  return store.value?.lend(n)
}
func exact_header_close(_ reader: UnsafeMutableRawPointer) {
  let store = Unmanaged<TestKeychain>.fromOpaque(reader).takeUnretainedValue()
  store.closing?()
  store.closes += 1
  if store.closes == 12 { store.closed.signal() }
}

func exact_origin_kept_write(_ engine: UnsafeMutableRawPointer, _ raw: UnsafeMutableRawPointer)
  -> Bool
{
  call(raw).kept
}
