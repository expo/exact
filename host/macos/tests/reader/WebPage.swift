import Network
import WebKit

#if os(iOS)
  import UIKit
#else
  import AppKit
#endif

@main @MainActor struct WebPage {
  static func wait(_ condition: () -> Bool, line: UInt = #line) {
    let end = Date(timeIntervalSinceNow: 12)
    while !condition() {
      precondition(Date() < end, "Timed out at line \(line)")
      _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
    }
  }

  static func refusal(_ reader: ExactWebViewReader) -> String? {
    #if os(iOS)
      (reader.subviews.first as? UILabel)?.text
    #else
      (reader.subviews.first as? NSTextField)?.stringValue
    #endif
  }

  static func main() throws {
    let parameters = NWParameters.tcp
    parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
    let server = try NWListener(using: parameters)
    var hits: [String] = []
    @Sendable func serve(_ connection: NWConnection, _ received: String) {
      connection.receive(minimumIncompleteLength: 1, maximumLength: 4096) { data, _, _, _ in
        guard let data else { return }
        let sent = received + String(decoding: data, as: UTF8.self)
        let post = sent.hasPrefix("POST ")
        // The body of a form can follow its headers.
        guard sent.hasSuffix(post ? "name=value" : "\r\n\r\n") else {
          return serve(connection, sent)
        }
        let path = sent.split(separator: " ")[1]
        precondition(post == ["/ok", "/window"].contains(path), sent)
        MainActor.assumeIsolated { hits.append(String(path)) }
        let status = path == "/go" ? "302 Found\r\nLocation: /end" : "200 OK"
        let attachment =
          path == "/attachment" ? "Content-Disposition: \" attachment; filename=a.txt\"\r\n" : ""
        let html =
          path == "/"
          ? """
          <meta name="viewport" content="width=device-width">
          <script>frames = 0; onmessage = () => frames += 1</script>
          <iframe src="/child"></iframe>
          <iframe srcdoc="<script>parent.postMessage(0, '*')</script>"></iframe>
          <iframe src="data:text/html,<script>parent.postMessage(0, '*')</script>"></iframe>
          <a id="blank" href="/blank" target="_blank">Window</a><a id="link" href="/link">Link</a>
          <a id="save" href="/file" download>Save</a>
          <form method="post" action="/post"><input name="name" value="value"></form>
          <div style="height:4000px"></div>
          """ : "<p>Next</p>"
        let reply =
          "HTTP/1.1 \(status)\r\nContent-Type: text/html\r\n\(attachment)Connection: close\r\n\r\n\(html)"
        connection.send(
          content: Data(reply.utf8), completion: .contentProcessed { _ in connection.cancel() })
      }
    }
    server.newConnectionHandler = { connection in
      connection.start(queue: .main)
      serve(connection, "")
    }
    server.start(queue: .main)
    defer { server.cancel() }
    wait { (server.port?.rawValue ?? 0) > 0 }
    let base = "http://127.0.0.1:\(server.port!.rawValue)"
    let frame = CGRect(x: 0, y: 0, width: 320, height: 300)
    #if os(iOS)
      let window = UIWindow(frame: UIScreen.main.bounds)
      window.rootViewController = UIViewController()
      window.makeKeyAndVisible()
      let parent = window.rootViewController!.view!
    #else
      _ = NSApplication.shared
      let window = NSWindow(contentRect: frame, styleMask: [], backing: .buffered, defer: true)
      let parent = window.contentView!
    #endif
    let reader = ExactWebViewReader(frame: frame)
    parent.addSubview(reader)
    defer {
      reader.detach()
      withExtendedLifetime(window) {}
    }
    var requests: [String] = []
    var busy = true
    // A full worker queue refuses a request for a moment.
    var full = 0
    var loads = 0
    let gate = ReaderPageGate(
      scripts: true, live: { true },
      loaded: {
        if busy {
          busy = false
          return false
        }
        loads += 1
        return true
      })
    var cancelled = false
    gate.ask = { token, value in
      if value.hasSuffix("/stale") {
        precondition(!cancelled)
        cancelled = true
        return .cancel
      }
      full += 1
      if full % 3 != 0 { return .busy }
      requests.append(value.replacingOccurrences(of: base, with: ""))
      // A stale answer must not release the suspended action.
      gate.answer(token - 1, true)
      DispatchQueue.main.async {
        gate.answer(
          token, ["/go", "/attachment", "/ok", "/window"].contains(where: value.hasSuffix))
      }
      return .sent
    }
    reader.present(
      session: 1, node: 2, generation: 3, document: 4, source: " \(base)/ ", width: 320,
      policy: { true }, resized: { _, _ in false }, makeGate: { _, _ in gate },
      csp: "", rules: "")
    wait { loads == 1 }
    let web = reader.content!
    func js(_ script: String) -> Int {
      var answer: Int?
      web.evaluateJavaScript(script) { value, _ in answer = value as? Int }
      wait { answer != nil }
      return answer!
    }
    precondition(requests.isEmpty && hits.contains("/child"))
    wait { js("frames") == 2 }
    #if os(iOS)
      var scrolled = false
      web.callAsyncJavaScript(
        """
        await new Promise(requestAnimationFrame)
        scrollTo(0, 540)
        await new Promise(requestAnimationFrame)
        return scrollY
        """, arguments: [:], in: nil, in: .defaultClient
      ) { result in
        scrolled = (try? result.get() as? Int) == 540
      }
      wait { scrolled }
    #else
      precondition(js("scrollTo(0, 540); scrollY") == 540)
    #endif
    func refused(_ script: String, count: Int) {
      _ = js(script + "; 1")
      if script.contains("/attachment") { wait { hits.contains("/attachment") } }
      wait { requests.count >= count && !web.isLoading }
      let y = js("scrollY")
      precondition(y == 540 && loads == 1, "y=\(y) loads=\(loads) requests=\(requests)")
    }
    refused(
      "document.getElementById('save').click(); document.getElementById('link').click()", count: 1)
    _ = js("location='/stale'; 1")
    wait { cancelled && !web.isLoading }
    refused("document.forms[0].submit()", count: 2)
    _ = js("history.pushState({}, '', '/read#place'); 1")
    wait { web.url?.fragment == "place" }
    refused("location='/go'", count: 4)
    _ = js("history.replaceState({}, '', '/'); 1")
    wait { web.url?.path == "/" }
    refused("location='/no'", count: 5)
    refused("location='/attachment'", count: 6)
    refused("document.getElementById('blank').click()", count: 7)
    _ = js("document.forms[0].action='/ok'; document.forms[0].submit(); 1")
    wait { loads == 2 }
    precondition(web.url?.path == "/ok")
    // An approved window takes the place of the page, and WebKit does not ask again.
    _ = js(
      """
      document.body.innerHTML = `<form method="post" action="/window" target="_blank">
        <input name="name" value="value"></form>`
      document.forms[0].submit(); 1
      """)
    wait { loads == 3 }
    precondition(web.url?.path == "/window")
    precondition(
      requests == [
        "push\n/\n/link", "form\n/\n/post", "automatic\n/read#place\n/go",
        "redirect\n/read#place\n/end",
        "automatic\n/\n/no", "automatic\n/\n/attachment", "push\n/\n/blank", "form\n/\n/ok",
        "form\n/ok\n/window",
      ], "\(requests)")
    precondition(
      Set(hits).isDisjoint(with: ["/link", "/file", "/stale", "/post", "/end", "/no", "/blank"]),
      "\(hits)")
    precondition(hits.filter { $0 == "/ok" }.count == 1 && hits.contains("/attachment"), "\(hits)")
    precondition(hits.filter { $0 == "/window" }.count == 1, "\(hits)")
    #if os(iOS)
      let bar = UIEdgeInsets(top: 0, left: 0, bottom: 60, right: 0)
      reader.covered = bar
      wait { web.scrollView.contentInset == bar }
    #else
      if #available(macOS 26.0, *) {
        reader.additionalSafeAreaInsets.bottom = 60
        wait { web.obscuredContentInsets.bottom == 60 }
      }
    #endif

    // The system ends the process of the page.
    web.navigationDelegate!.webViewWebContentProcessDidTerminate!(web)
    #if os(iOS)
      precondition(reader.content !== web && reader.content != nil, "a dead page stays")
    #else
      precondition(reader.content == nil && refusal(reader) == "Unable to display this page.")
      reader.reload()
      precondition(reader.content != nil && reader.subviews.count == 1)
    #endif

    reader.present(
      session: 1, node: 2, generation: 3, document: 4, source: "https://", width: 320,
      policy: { true }, resized: { _, _ in true },
      makeGate: { _, _ in ReaderPageGate(scripts: true, live: { true }, loaded: { true }) },
      csp: "", rules: "")
    precondition(refusal(reader) == "Unable to display this page.")
    print("passed", requests, hits)
  }
}
