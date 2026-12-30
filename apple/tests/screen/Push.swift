import Foundation

enum UIBackgroundFetchResult { case noData, newData, failed }
@MainActor final class UIApplication {
  static let shared = UIApplication()
  var delegate: AnyObject? = AppDelegate()
}
@MainActor final class AppDelegate {
  var pendingSession: SessionView?
}
@MainActor final class SessionView {
  let session = UnsafeMutableRawPointer(bitPattern: 1)
  var bodies = [String]()
  var pending = Set<UInt64>()
  func take() { fatalError("published before adoption") }
}
@MainActor func wakeSession(start: Bool) -> SessionView? {
  let app = UIApplication.shared.delegate as! AppDelegate
  if start && app.pendingSession == nil { app.pendingSession = SessionView() }
  return app.pendingSession
}
@MainActor func finishWindowlessTurn(_: SessionView) {}
@MainActor func exact_push_wake(
  _: UnsafeMutableRawPointer, _ bytes: UnsafePointer<UInt8>?, _ count: Int, _ first: inout UInt64,
  _ end: inout UInt64
) -> Bool {
  let view = wakeSession(start: false)!
  let record = try! JSONDecoder().decode(
    [String: String].self, from: Data(bytes: bytes!, count: count))
  view.bodies.append(record["data"]!)
  first = UInt64(view.bodies.count)
  end = first + 1
  view.pending.insert(first)
  return true
}
@MainActor func exact_push_pending(_: UnsafeMutableRawPointer, _ first: UInt64, _ end: UInt64)
  -> Bool
{
  precondition(end == first + 1)
  return wakeSession(start: false)!.pending.contains(first)
}

@main struct Check {
  @MainActor static func main() {
    let ui = UIApplication.shared
    let app = ui.delegate as! AppDelegate
    var replies = [[UIBackgroundFetchResult]](repeating: [], count: 4)
    func send(_ index: Int, _ aps: [String: Any]) {
      app.application(ui, didReceiveRemoteNotification: ["aps": aps, "data": ["visitor": index]]) {
        replies[index].append($0)
      }
    }
    send(0, ["content-available": true])
    send(1, ["content-available": 1, "alert": "Visitor"])
    precondition(app.pendingSession == nil)
    send(2, ["content-available": 1])
    send(3, ["content-available": 1])
    let view = app.pendingSession!
    precondition(view.bodies == [#"{"visitor":2}"#, #"{"visitor":3}"#])
    precondition(replies[2].isEmpty && replies[3].isEmpty)
    view.pending.remove(2)
    let limit = Date().addingTimeInterval(5)
    while replies[2].isEmpty && Date() < limit {
      RunLoop.main.run(mode: .default, before: limit)
    }
    view.pending.remove(1)
    // Let a late answer and the deadline of the answered send both reach the run loop.
    let pass = CFRunLoopObserverCreateWithHandler(
      nil, CFRunLoopActivity.beforeWaiting.rawValue, false, CFIndex.max
    ) { _, _ in CFRunLoopStop(CFRunLoopGetMain()) }
    CFRunLoopAddObserver(CFRunLoopGetMain(), pass, .commonModes)
    CFRunLoopRunInMode(.defaultMode, 1, false)
    guard replies == [[.noData], [.noData], [.failed], [.newData]] else {
      print(replies)
      exit(1)
    }
  }
}
