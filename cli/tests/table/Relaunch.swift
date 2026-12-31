import AppKit

enum CheckLaunch: ExactLaunchPart {
  static func launch() throws -> () -> Void {
    let home = URL(fileURLWithPath: NSHomeDirectory())
    let first = home.appendingPathComponent("first")
    let second = FileManager.default.fileExists(atPath: first.path)
    let pid = String(getpid())
    if !second { try pid.write(to: first, atomically: true, encoding: .utf8) }
    let approved = home.appendingPathComponent("approved")
    let deadline = Date(timeIntervalSinceNow: 25)
    var change = false
    var restart = false
    let timer = Timer(timeInterval: 0.05, repeats: true) { timer in
      MainActor.assumeIsolated {
        guard Date() < deadline else {
          NSLog("Timed out waiting for release or windows in process %@", pid)
          exit(2)
        }
        guard let app = NSApp.delegate as? ExactMacAppDelegate, let view = app.sessionView else {
          return
        }
        let other = NSApp.windows.compactMap { ($0 as? ExactWindow)?.sessionView }
          .filter { !$0.isPrimaryWindow && !$0.retired }
        func id(_ key: String) -> UInt32? { view.testIds.first { $0.value == key }?.key }
        func value(_ host: SessionView) -> String? {
          guard let key = host.testIds.first(where: { $0.value == "value" })?.key else {
            return nil
          }
          return host.snapshot?.text(key)
        }
        guard let current = value(view) else { return }
        let multiple = id("another") != nil
        let a = NSRect(x: 47, y: 60, width: 510, height: 400)
        let b = NSRect(x: 85, y: 70, width: 455, height: 370)
        if second {
          // A successor can only report. It must never request another launch.
          guard current == "After 2 1", view.window?.frame == a else { return }
          if multiple {
            guard other.count == 1, other[0].window?.frame == b, value(other[0]) == "After 2 0"
            else { return }
          }
          let parent = try! String(contentsOf: first, encoding: .utf8)
          precondition(parent != pid)
          let result = multiple ? "two windows" : "stayed"
          precondition((try? String(contentsOf: approved, encoding: .utf8)) == result)
          NSLog("Processes %@ and %@, %@, %@", parent, pid, result, current)
          try! result.write(
            to: home.appendingPathComponent("done"), atomically: true, encoding: .utf8)
          exit(0)
        }
        guard let button = id("restart") else { return }
        if !change {
          change = true
          view.window!.setFrame(a, display: false)
          precondition(view.performAccessiblePress(id("change")!))
          if multiple { precondition(view.performAccessiblePress(id("another")!)) }
          return
        }
        guard current == "Before 0 1" else { return }
        if !restart {
          if multiple {
            guard other.count == 1, value(other[0]) == "Before 0 0" else { return }
            other[0].window!.setFrame(b, display: false)
          }
          restart = true
          if !multiple {
            precondition(view.performAccessiblePress(button))
            return
          }
        }
        guard multiple || id("stayed") != nil else { return }
        timer.invalidate()
        try! (multiple ? "two windows" : "stayed").write(
          to: approved, atomically: true, encoding: .utf8)
        precondition(view.performAccessiblePress(button))
      }
    }
    RunLoop.main.add(timer, forMode: .default)
    return { timer.invalidate() }
  }
}
