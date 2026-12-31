extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    func fail(_ message: String) -> Never {
      FileHandle.standardError.write(Data((message + "\n").utf8))
      fatalError(message)
    }
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let host = sessionView, macCoreOffMain == expectsWorker else {
      fail("wrong session")
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(5)
      while !ready() {
        guard Date() < deadline else { fail("waiting for \(label) \(host.sessionError())") }
        RunLoop.main.run(mode: .default, before: deadline)
      }
    }
    until("controls") { host.testIds.values.contains("Close") }
    guard let dialogs = host.dialogHostStorage as? MacDialogHost else { fail("no dialogs") }
    func find(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    let panel = find("panel")
    let events = find("events")
    func press(_ name: String) {
      if name == "Escape" {
        dialogs.requestCloseTopmost()
      } else if !host.performAccessiblePress(find(name)) {
        fail("press \(name)")
      }
      until(name) { macEditsSettled(host) }
    }
    let modal = ["Close", "Request", "Script"]
    let popover = ["Hide", "Target", "Toggle", "Hide action", "Toggle action"]
    for opener in ["Popover", "Modal"] {
      let sheet = opener == "Modal"
      for command in modal + popover + ["Escape"] {
        press(opener)
        let label = "\(command) on \(opener)"
        guard dialogs.isOpenDialog(panel), (dialogs.modal == panel) == sheet else {
          fail("did not open \(opener) for \(command)")
        }
        press(command)
        let stays = command != "Escape" && sheet != modal.contains(command)
        let log =
          !sheet || stays
          ? "Opened"
          : (command == "Request" || command == "Escape" ? "Opened cancel close" : "Opened close")
        let heard = host.snapshot!.text(events)
        let open = dialogs.isOpenDialog(panel)
        guard open == stays, heard == log else {
          fail("\(label) open=\(open) events=\(heard), expected open=\(stays) events=\(log)")
        }
        if stays { press(sheet ? "Close" : "Hide") }
      }
    }
  }
}
