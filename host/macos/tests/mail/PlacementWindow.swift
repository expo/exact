// A list that starts at its end opens there, and a chat that follows its end
// is pinned before its first fill and follows appends until the reader leaves
// (LLP 1172.002.001), on the worker and the main thread.
extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func check(_ ok: Bool, _ message: @autoclosure () -> String) {
      if !ok { fatalError(message()) }
    }
    check(macCoreOffMain == expectsWorker, "wrong delivery path")
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func expect(_ name: String, _ value: String) {
      let deadline = Date().addingTimeInterval(10)
      while find(name).flatMap({ host.snapshot?.text($0) }) != value {
        if Date() > deadline { fatalError("\(name) expected \(value)") }
        window.layoutIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    func list(_ name: String) -> SceneScrollView {
      guard let id = find(name), let view = host.views[id] as? SceneScrollView else {
        fatalError("missing \(name)")
      }
      return view
    }
    // Returns the milliseconds until the list rests at `desired`.
    @discardableResult func waitForOffset(_ name: String, _ desired: Double) -> Int {
      let start = Date()
      while abs(list(name).mainAxis().offset - desired) > 0.01 {
        if Date().timeIntervalSince(start) > 4 {
          fatalError("\(name) expected \(desired), got \(list(name).mainAxis())")
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.005))
      }
      return Int(Date().timeIntervalSince(start) * 1000)
    }
    func settle() { RunLoop.main.run(until: Date().addingTimeInterval(0.3)) }
    func press(_ name: String) {
      guard let id = find(name), host.performAccessiblePress(id) else {
        fatalError("missing \(name)")
      }
    }
    func move(_ name: String, _ offset: Double) {
      guard let id = find(name), scriptAppScroll(host, id, offset), scriptAppScrollSettle(host, id)
      else { fatalError("cannot scroll \(name)") }
    }
    expect("counts", "0:40")
    waitForOffset("history", 1400)
    settle()
    check(
      list("history").mainAxis().offset == 1400,
      "the history left its end \(list("history").mainAxis())")
    check(
      list("chat").mainAxis().maximum == 0, "the empty chat has a range \(list("chat").mainAxis())")
    press("fill")
    expect("counts", "14:40")
    let fill = waitForOffset("chat", 360)
    press("add")
    expect("counts", "17:40")
    let append = waitForOffset("chat", 480)
    move("chat", 100)
    settle()
    press("add")
    expect("counts", "20:40")
    settle()
    check(
      list("chat").mainAxis().offset == 100,
      "an append moved a reader away from the end \(list("chat").mainAxis())")
    move("chat", 600)
    settle()
    press("add")
    expect("counts", "23:40")
    waitForOffset("chat", 720)
    // A wheel or key moves the clip without a live scroll and still leaves the end.
    let chat = list("chat")
    chat.contentView.scrollToPosition(CGPoint(x: 0, y: 300))
    chat.reflectScrolledClipView(chat.contentView)
    settle()
    press("add")
    expect("counts", "26:40")
    settle()
    check(
      chat.mainAxis().offset == 300,
      "an append moved a reader who left without a gesture \(chat.mainAxis())")
    // One gesture can reach the end and leave it, or leave it and come back. Each
    // of its samples is the reader's, on the worker as on the main thread.
    func drag(_ name: String, _ offsets: [Double]) {
      guard let id = find(name) else { fatalError("missing \(name)") }
      for offset in offsets {
        guard scriptAppScroll(host, id, offset) else { fatalError("cannot scroll \(name)") }
        settle()
      }
      guard scriptAppScrollSettle(host, id) else { fatalError("cannot settle \(name)") }
      settle()
    }
    drag("chat", [840, 120])
    press("add")
    expect("counts", "29:40")
    settle()
    let left = chat.mainAxis().offset
    drag("chat", [600, 960])
    press("add")
    expect("counts", "32:40")
    settle()
    let returned = chat.mainAxis().offset
    check(
      left == 120 && returned == 1080,
      "a gesture's later samples were lost: left the end for \(left), returned for \(returned)")
    press("say")
    expect("counts", "32:41")
    settle()
    check(
      list("history").mainAxis().offset == 1400,
      "a start at the end followed an append \(list("history").mainAxis())")
    // A visible target needs no clip movement. Its reveal must still cancel
    // a pending end, with the append in either the same or the preceding turn.
    chat.beginScriptedScroll()
    settle()
    press("both")
    expect("counts", "33:41")
    settle()
    chat.finishScrollSettle()
    settle()
    check(chat.mainAxis().offset == 1080, "the append overrode its reveal \(chat.mainAxis())")
    move("chat", 1120)
    settle()
    chat.beginScriptedScroll()
    settle()
    press("add")
    expect("counts", "36:41")
    press("reveal")
    settle()
    chat.finishScrollSettle()
    settle()
    check(chat.mainAxis().offset == 1120, "rest overrode a later reveal \(chat.mainAxis())")
    let path = expectsWorker ? "worker" : "main thread"
    print("List placement on the \(path): first fill \(fill) ms, append \(append) ms")
  }
}
