@MainActor func exact_app_module_activation(
  _ view: SessionView, _ package: String, _ name: String, _ bytes: UnsafePointer<UInt8>?,
  _ count: Int
) -> Bool {
  precondition(package == "@exact/notifications" && name == "notificationclick")
  let data = Data(bytes: bytes!, count: count)
  view.answers.append(try! JSONDecoder().decode([String: String].self, from: data))
  return true
}

extension SessionView {
  var session: SessionView? { self }
  func take() {}
}

extension Probe {
  static func main() async {
    let app = AppDelegate()
    UIApplication.shared.delegate = app
    receiveReminderTaps(app)
    let id = "exact.7.1.gate.1"
    let answer = response(1, id: id, action: "approve")
    await deliver(answer)
    await deliver(response(2, id: id, action: "approve"))
    _ = reminderLocation(UIWindowScene(), .init(notificationResponse: answer))
    let peer = SessionView()
    peer.identity = 8
    readyForClicks(peer)
    let view = SessionView()
    readyForClicks(view)
    precondition(view.answers.map { $0["action"] } == ["approve", "approve"], "early answer lost")
    let reply = UNTextInputNotificationResponse(response(3, id: id).notification, "reply", nil)
    reply.userText = "Gate"
    await deliver(reply)
    await deliver(response(4, id: id, path: ""))
    await deliver(response(5, id: id, action: UNNotificationDismissActionIdentifier))
    precondition(view.answers.count == 4 && peer.answers.isEmpty)
    precondition(
      view.answers[2] == ["action": "reply", "reply": "Gate", "id": "gate.1", "data": "{}"])
    precondition(view.answers[3]["action"] == "")
    print("ok")
  }
}
