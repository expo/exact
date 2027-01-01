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
    for url in [
      "http://chat.example.com", "https://chat.example.com:444", "https://other.example.com",
    ] {
      var secrets = HeaderSecrets(seal: prefix, testReader: nil)
      var fields = [("Authorization", "\u{1}\(prefix)chat.session\u{1}")]
      precondition(secrets.fill(&fields, at: URL(string: url)!)?.contains("did not seal") == true)
    }
    let other = LocalServer { peer, _ in
      LocalServer.reply(peer)
      return false
    }
    let api = LocalServer { peer, request in
      if request.path == "/redirect" {
        LocalServer.reply(peer, status: 307, headers: "Location: \(other.origin)/other\r\n")
      } else if request.path == "/echo" {
        LocalServer.reply(peer, headers: "X-Reply: echo-test-value\r\n")
      } else {
        LocalServer.reply(peer)
      }
      return false
    }
    let boundary = CarrierBoundary()
    let owner = DispatchQueue(label: "collection")
    let carrier = URLCarrier(queue: owner)
    carrier.attach(session: Unmanaged.passUnretained(boundary).toOpaque(), changed: {})
    let keychain = TestKeychain()
    func start(_ method: String, _ path: String, released: (() -> Void)? = nil) -> UInt64 {
      let call = CarrierCall(api.origin + path, method, Data())
      call.reader = Unmanaged.passUnretained(keychain).toOpaque()
      let handle = String(repeating: "a", count: 32) + "chat.session"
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
    precondition(send("GET", "/me", "first-test-value").status == 200)
    precondition(api.requests.first?.headers["authorization"] == "Bearer first-test-value")
    if send("POST", "/redirect", "first-test-value").kind != 1 || !other.requests.isEmpty {
      print("redirect")
      exit(1)
    }
    let absent = send("POST", "/retry", nil)
    precondition(absent.kind == 4 && absent.message.contains("is absent"))
    precondition(send("POST", "/retry", "renewed-test-value").status == 200)
    precondition(api.requests.count == 3)
    precondition(api.requests.last?.headers["authorization"] == "Bearer renewed-test-value")
    if send("GET", "/echo", "echo-test-value").kind != 1 {
      print("echo")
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
    precondition(api.requests.count == 4)
    api.close()
    other.close()
  }
}

func headerOrigins() -> [(String, String)] { [("chat.session", "https://chat.example.com")] }

final class TestKeychain {
  var value: LentBytes?
  var block: (() -> Void)?
}
func exact_header_open(_ app: String, _ reader: UnsafeMutableRawPointer?)
  -> UnsafeMutableRawPointer?
{
  precondition(app == "example.rooms")
  return reader
}
func exact_header_read(
  _ reader: UnsafeMutableRawPointer, _ name: String, _ n: UnsafeMutablePointer<Int>
) -> UnsafePointer<UInt8>? {
  precondition(name == "chat.session")
  let store = Unmanaged<TestKeychain>.fromOpaque(reader).takeUnretainedValue()
  store.block?()
  return store.value?.lend(n)
}
func exact_header_close(_ reader: UnsafeMutableRawPointer) {}
