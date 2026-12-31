import AppKit
import WebKit

@main
struct ReaderTaps {
  @MainActor static func main() {
    NSApplication.shared.setActivationPolicy(.prohibited)
    Task {
      await check(scripted: false, all: true)
      await check(scripted: true, all: true)
      await check(scripted: false)
      await check(scripted: true)
      exit(0)
    }
    NSApplication.shared.run()
  }

  @MainActor static func check(scripted: Bool, all: Bool = false) async {
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [],
      backing: .buffered, defer: true)
    let reader = ExactWebViewReader(frame: window.contentView!.bounds)
    window.contentView!.addSubview(reader)
    window.setFrameOrigin(NSPoint(x: -20000, y: 0))
    window.orderFrontRegardless()
    defer { window.orderOut(nil) }
    var html = try! Data(
      contentsOf: URL(fileURLWithPath: "../../apple/tool/tests/reader/taps.html"))
    let path = scripted ? "script" : "refresh"
    if all {
      let attempt =
        scripted
        ? "<script>onload=()=>setTimeout(()=>location='https://example.com/script')</script>"
        : "<meta http-equiv='refresh' content='0;url=https://example.com/refresh'>"
      let body = String(decoding: html, as: UTF8.self).components(separatedBy: "<script>")[0]
      html = Data((attempt + body).utf8)
    }
    var loads = 0
    var reports: [String] = []
    let receive: @MainActor (String?) -> Bool = { _ in true }
    reader.present(
      session: 1, node: 1, generation: 1, document: .max,
      source: "data:text/html;base64," + html.base64EncodedString(),
      width: Float(reader.frame.width), policy: { true }, resized: { _, _ in true },
      loaded: {
        loads += 1
        return true
      },
      receive: scripted ? receive : nil,
      makeGate: { policy, height in
        let gate =
          scripted
          ? ReaderTapGate(localPolicy: policy, height: height)
          : ReaderLinkGate(localPolicy: policy, height: height)
        gate.reportsAll = all
        gate.report = { _, url in
          reports.append(url)
          return true
        }
        return gate
      }, csp: CommandLine.arguments[1], rules: CommandLine.arguments[2])
    func expect(_ what: String, _ ready: () async -> Bool) async {
      let end = Date(timeIntervalSinceNow: 10)
      while !(await ready()) {
        precondition(Date() < end, "\(what), got \(reports)")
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
    if all {
      await expect(path) { !reports.isEmpty }
      precondition(reports == ["automatic\nhttps://example.com/" + path], "\(reports)")
      reports.removeAll()
    }
    precondition(reports.isEmpty, "script on load: \(reports)")
    if scripted && !all {
      click(90)
      await expect("delayed click") {
        let text = try? await web.evaluateJavaScript("document.querySelector('button').textContent")
        return text as? String == "Turned"
      }
      precondition(reports.isEmpty, "delayed click: \(reports)")
    }
    click(150)
    await expect("pressed form") { !reports.isEmpty }
    precondition(reports == ["form\nhttps://example.com/send"])
    click(210)
    await expect("button action") { reports.count >= 2 }
    precondition(reports == ["form\nhttps://example.com/send", "form\nhttps://example.com/save"])
    reports.removeAll()
    click(20)
    await expect("pressed link") { !reports.isEmpty }
    precondition(reports == ["https://example.com/notes"] && loads == 1)
    precondition(web.url?.absoluteString == (scripted ? "exact:document" : "about:blank"))
    guard scripted && !all else {
      weak var previous: WKNavigationDelegate?
      previous = web.navigationDelegate
      reader.detach()
      await expect("release detached gate") { previous == nil }
      return
    }
    let gate = web.navigationDelegate as! ReaderTapGate
    let second = await gate.decision(
      URL(string: reports[0]), .linkActivated, fromMain: true, toMain: true, current: web.url)
    await gate.retry?.value
    precondition(second == .cancel && reports.count == 1, "reused press: \(reports)")
    reports.removeAll()
    func pressTurn(_ script: String) async {
      _ = try! await web.evaluateJavaScript(
        """
        turn.onclick = () => {
          \(script)
          turn.textContent = "Done"
        }
        turn.textContent = "Ready"
        """)
      click(90)
      await expect("form attempt") {
        let text = try? await web.evaluateJavaScript("turn.textContent")
        return text as? String == "Done"
      }
      await gate.retry?.value
    }
    await pressTurn(
      """
      form.onsubmit = event => event.preventDefault()
      form.requestSubmit()
      form.onsubmit = null
      form.querySelector('input').name = 'getAttribute'
      form.requestSubmit(form.querySelector('[formaction]'))
      """)
    await expect("submission after cancellation") { !reports.isEmpty }
    precondition(reports == ["form\nhttps://example.com/save"], "canceled form used the press")
    reports.removeAll()
    for setup in [
      "form.target = '_blank'",
      "form.target = ' _self '",
      "form.querySelector('button').formTarget = '_blank'",
      "form.method = 'dialog'",
      "form.action = 'mailto:reply'",
      "form.querySelector('button').setAttribute('formaction', '')",
      "document.head.insertAdjacentHTML('beforeend', '<base target=_blank>')",
    ] {
      await pressTurn(
        """
        const form = document.forms[0].cloneNode(true)
        document.body.append(form)
        \(setup)
        form.querySelector('button').click()
        form.remove()
        """)
      precondition(!gate.takePress() && reports.isEmpty, "ineligible form: \(setup), \(reports)")
    }
  }
}
