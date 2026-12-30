import ExactModules
import Foundation
import UserNotifications

@MainActor final class SessionView {
  var session: SessionView? { self }
  var retired = false
  let window: Int? = 1
  var turns = 0
  var titles: [String] = []
  func take() { turns += 1 }
}

@MainActor func exact_app_module_emit(
  _ view: SessionView, _ package: String, _ name: String, _ bytes: UnsafePointer<UInt8>?,
  _ size: Int
) -> Bool {
  precondition(package == "@exact/notifications" && name == "notificationshow")
  let data = Data(bytes: bytes!, count: size)
  let fields = try! JSONDecoder().decode([String: String].self, from: data)
  view.titles.append(fields["title"]!)
  return true
}

@main @MainActor struct Probe {
  static func main() async {
    let center = UNUserNotificationCenter.current()
    center.status = .authorized
    let call = CallContext(
      sessionId: 1, generation: 1, owner: 0, requestId: 1, origin: .app,
      userActivation: false, foreground: true)
    for launch in [false, true] {
      let view = SessionView()
      let module = ExactNotificationsModule()
      if !launch { hearReminders(view, module) }
      let title = launch ? "Launch" : "Window"
      let note = ExactNotifications_ScheduleLocalArgs(
        id: "tea", title: title, at: Date().timeIntervalSince1970 * 1000 + 5000)
      try! await module.scheduleLocal(context: call, args: note)
      if launch { hearReminders(view, module) }
      let request = center.posted!
      let notification = UNNotification(request, Date())
      let router = center.delegate as! ExactNotificationsCenterRouter
      let options = await withCheckedContinuation { done in
        router.userNotificationCenter(center, willPresent: notification) {
          done.resume(returning: $0)
        }
      }
      precondition(options.contains(.banner))
      let deadline = ContinuousClock.now + .seconds(5)
      while view.turns == 0 {
        precondition(ContinuousClock.now < deadline, "missed \(title) reminder")
        try! await Task.sleep(for: .milliseconds(10))
      }
      view.retired = true
      router.show(request, remote: false, options: options)?()
      precondition(view.titles == [title] && view.turns == 1, "retired window received a show")
      module.destroy()
    }
    print("ok")
  }
}
