import AppKit
import WebKit

@main
struct ReaderTaps {
  @MainActor static func main() {
    NSApplication.shared.setActivationPolicy(.prohibited)
    Task {
      await check()
      exit(0)
    }
    NSApplication.shared.run()
  }

  @MainActor static func check() async {
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [],
      backing: .buffered, defer: true)
    let reader = ExactWebViewReader(frame: window.contentView!.bounds)
    window.contentView!.addSubview(reader)
    window.orderFrontRegardless()
    let html = try! Data(
      contentsOf: URL(fileURLWithPath: "../../apple/tool/tests/reader/taps.html"))
    var loads = 0
    var links: [String] = []
    reader.present(
      session: 1, node: 1, generation: 1, document: .max,
      source: "data:text/html;base64," + html.base64EncodedString(),
      width: Float(reader.frame.width), policy: { true }, resized: { _, _ in true },
      loaded: {
        loads += 1
        return true
      },
      receive: { _ in true },
      makeGate: { policy, height in
        let gate = ReaderTapGate(localPolicy: policy, height: height)
        gate.report = { _, url in
          links.append(url)
          return true
        }
        return gate
      }, csp: CommandLine.arguments[1], rules: CommandLine.arguments[2])
    func expect(_ what: String, _ ready: () async -> Bool) async {
      let end = Date(timeIntervalSinceNow: 10)
      while !(await ready()) {
        precondition(Date() < end, "\(what), got \(links)")
        try? await Task.sleep(nanoseconds: 50_000_000)
      }
    }
    await expect("load") { loads == 1 }
    let web = reader.content!
    func click(_ y: CGFloat) {
      let point = web.convert(CGPoint(x: 24, y: y), to: nil)
      for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
        window.sendEvent(
          NSEvent.mouseEvent(
            with: type, location: point, modifierFlags: [],
            timestamp: ProcessInfo.processInfo.systemUptime,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1,
            pressure: 1)!)
      }
    }
    precondition(links.isEmpty, "script on load: \(links)")
    click(90)
    await expect("delayed click") {
      let text = try? await web.evaluateJavaScript("document.querySelector('button').textContent")
      return text as? String == "Turned"
    }
    precondition(links.isEmpty, "delayed click: \(links)")
    click(20)
    await expect("pressed link") { !links.isEmpty }
    precondition(links == ["https://example.com/notes"] && loads == 1)
    precondition(web.url?.absoluteString == "exact:document")
    let gate = web.navigationDelegate as! ReaderTapGate
    let second = await gate.decision(
      URL(string: links[0]), .linkActivated, fromMain: true, toMain: true, current: web.url)
    await gate.retry?.value
    precondition(second == .cancel && links.count == 1, "reused press: \(links)")
  }
}
