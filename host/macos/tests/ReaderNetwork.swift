import AppKit
import WebKit

/// A document with scripts asks a server on this machine in every way that it knows.
@main
struct ReaderNetwork {
  static let roads = [
    "the document's call", "a child's call", "a refused child's call", "a call inside a child",
    "fetch", "beacon", "image", "preconnect",
  ]

  /// One port for each road, for datagrams and connections.
  @MainActor final class Server {
    private var sockets: [[Int32]] = []
    private(set) var ports: [UInt16] = []
    private var reached = Set<Int>()

    init() {
      for _ in roads {
        let stream = socket(AF_INET, SOCK_STREAM, 0)
        let datagram = socket(AF_INET, SOCK_DGRAM, 0)
        var address = sockaddr_in()
        address.sin_family = sa_family_t(AF_INET)
        address.sin_addr.s_addr = inet_addr("127.0.0.1")
        var size = socklen_t(MemoryLayout<sockaddr_in>.size)
        withUnsafeMutablePointer(to: &address) {
          $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            precondition(bind(stream, $0, size) == 0 && getsockname(stream, $0, &size) == 0)
            precondition(bind(datagram, $0, size) == 0 && listen(stream, 8) == 0)
          }
        }
        sockets.append([stream, datagram])
        ports.append(UInt16(bigEndian: address.sin_port))
      }
    }

    /// The roads on which something has arrived.
    func arrived() -> [String] {
      for (road, pair) in sockets.enumerated() {
        var polled = pair.map { pollfd(fd: $0, events: Int16(POLLIN), revents: 0) }
        if poll(&polled, 2, 0) > 0 { reached.insert(road) }
      }
      return reached.sorted().map { roads[$0] }
    }
  }

  static func document(_ ports: [UInt16]) -> String {
    """
    <meta http-equiv="Content-Security-Policy" content="frame-src 'none'">
    <body><script>
      const ports = \(ports), peers = [];
      function call(road, view) {
        const peer = new view.RTCPeerConnection(
          { iceServers: [{ urls: "stun:127.0.0.1:" + ports[road] }] });
        peers.push(peer);
        peer.createDataChannel("x");
        peer.setLocalDescription();
      }
      const child = attributes => {
        const frame = Object.assign(document.createElement("iframe"), attributes);
        document.body.append(frame);
        return frame.contentWindow;
      };
      const url = road => `http://127.0.0.1:${ports[road]}/`;
      [
        () => call(0, window),
        () => call(1, child({})),
        () => call(2, child({ src: "data:,Refused" })),
        () => child({ src: "javascript:parent.call(3, self)" }),
        () => fetch(url(4)).catch(() => 0),
        () => navigator.sendBeacon(url(5), "x"),
        () => { new Image().src = url(6); },
        () => {
          const hint = document.createElement("link");
          hint.rel = "preconnect";
          hint.href = url(7);
          document.head.append(hint);
        },
      ].forEach(road => { try { road() } catch {} });
      parent.postMessage("asked", "*");
    </script>
    """
  }

  @MainActor static func main() async {
    NSApplication.shared.setActivationPolicy(.prohibited)
    let reader = ExactWebViewReader(frame: NSRect(x: 0, y: 0, width: 200, height: 40))
    // The window never shows.
    let window = NSWindow(
      contentRect: reader.frame, styleMask: [], backing: .buffered, defer: true)
    window.contentView!.addSubview(reader)
    func wait(_ done: () -> Bool) async -> Bool {
      for _ in 0..<3000 where !done() { try? await Task.sleep(nanoseconds: 10_000_000) }
      return done()
    }

    let closed = Server()
    let open = Server()
    var asked = false
    reader.present(
      session: 1, node: 1, generation: 1, document: .max,
      source: "data:text/html;base64," + Data(document(closed.ports).utf8).base64EncodedString(),
      width: 200, policy: { true }, resized: { _, _ in true },
      receive: {
        asked = $0 == "asked"
        return true
      },
      csp: CommandLine.arguments[1], rules: CommandLine.arguments[2])
    guard await wait({ asked }) else { fatalError("the document did not run") }

    // The same document, later and without the reader, reaches every port.
    let plain = WKWebView(frame: reader.frame)
    window.contentView!.addSubview(plain)
    plain.loadHTMLString(document(open.ports), baseURL: nil)
    guard await wait({ open.arrived() == roads }) else { fatalError("only \(open.arrived())") }
    guard closed.arrived().isEmpty else { fatalError("reached by \(closed.arrived())") }
  }
}
