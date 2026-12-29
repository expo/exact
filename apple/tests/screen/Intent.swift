import CoreGraphics
import Foundation

class UIResponder: NSObject {}
final class AppDelegate: UIResponder {
  var count = 0
  func allocateSessionId() -> Int {
    count += 1
    return count
  }
  func sharedExactApp() -> Int { 1 }
}
enum UIScreen {
  static let main = UIScreenSize()
  struct UIScreenSize { let bounds = CGRect(x: 0, y: 0, width: 320, height: 480) }
}
final class SceneDelegate {
  var window: SceneDelegate? { self }
  var delegate: AnyObject? { self }
  var rootViewController: AnyObject? = ScreenController()
}
final class ScreenController {
  var location = "/"
  var restorationActivity: String? = "previous"
  func handled(_ location: String) {}
  var sessions: [SessionView] = []
  var soleSession: SessionView? { sessions.first }
}
final class UIApplication {
  static let shared = UIApplication()
  var delegate: AnyObject? = AppDelegate()
  var connectedScenes: [SceneDelegate] = []
  enum State { case inactive, background }
  let applicationState = State.inactive
  static let willResignActiveNotification = Notification.Name("resign")
  static let didEnterBackgroundNotification = Notification.Name("background")
  enum Startup { case standalone, origin, account, canvas }
  var startup = Startup.standalone
  var requests = 0
}
protocol ForegroundContinuableIntent {}
struct Intent: ForegroundContinuableIntent {}
extension ForegroundContinuableIntent {
  func continueInForeground(alwaysConfirm: Bool) async throws {
    try await requestToContinueInForeground()
  }
  func requestToContinueInForeground() async throws {
    UIApplication.shared.requests += 1
    throw ToolFailure.unavailable
  }
}
final class SessionView {
  var frame: CGRect
  var viewport: CGSize
  var font: Float = 17
  var window: AnyObject?
  var transport: TransportOwner?
  let session: UnsafeMutableRawPointer?
  init(frame: CGRect, identity: Int, openAtCreation: Bool, exactApp: Int) {
    switch UIApplication.shared.startup {
    case .canvas: session = nil
    case .origin, .account: session = nil
    case .standalone: session = raw
    }
    self.frame = frame
    viewport = frame.size
  }
  func open(_ location: String) { engine.url = location }
  func dispose() {}
  func setNeedsLayout() {}
  func take() { engine.frames.append(viewport) }
}
final class Engine {
  var url = ""
  var kept: Data?
  var frames: [CGSize] = []
  var sizes: [CGSize] = []
}
let engine = Engine()
let raw = UnsafeMutableRawPointer(bitPattern: 1)!
let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
let file = folder.appendingPathComponent("exact-kept.bin")
final class TransportOwner {
  var persistKept = true
  var carrier: TransportOwner { self }
  static func readKeptData() -> Data? { try? Data(contentsOf: file) }
  func attach(session: UnsafeMutableRawPointer, changed: () -> Void) {}
  func openKept(location: String, kept: Data) -> Bool {
    guard engine.url.isEmpty else { return false }
    engine.kept = kept
    engine.url = location
    return true
  }
}
func exact_session_open(_ id: UnsafeMutableRawPointer, _ url: UnsafePointer<UInt8>?, _ count: Int)
  -> Bool
{
  engine.url = String(decoding: UnsafeBufferPointer(start: url, count: count), as: UTF8.self)
  return true
}
func exact_session_resize(_ id: UnsafeMutableRawPointer, _ w: Float, _ h: Float, _ font: Float)
  -> Bool
{
  engine.sizes.append(CGSize(width: CGFloat(w), height: CGFloat(h)))
  return true
}
func exact_session_tool(
  _ s: UnsafeMutableRawPointer, _ a: UInt32, _ r: UInt32, _ f: UInt32,
  _ bytes: UnsafePointer<UInt8>?, _ count: Int, _ value: inout Double, _ failed: inout Bool
) -> Int {
  1
}
func widgetFolder() -> URL? { folder }
let widgetValues = [("note.values", ["note"], "count"), ("list.rows", ["list"], "items")]
final class WidgetCenter {
  static let shared = WidgetCenter()
  var kinds: [String] = []
  func reloadTimelines(ofKind kind: String) { kinds.append(kind) }
}
func exact_session_widget_values(
  _ session: UnsafeMutableRawPointer, _ names: [UInt8], _ length: Int,
  _ bytes: inout UnsafePointer<UInt8>?, _ count: inout Int
) -> Int {
  let value: StaticString = names == Array("count".utf8) ? "1" : "Book"
  bytes = value.utf8Start
  count = value.utf8CodeUnitCount
  return 1
}

@main struct Check {
  @MainActor static func main() async throws {
    var failures = [String]()
    func check(_ ok: Bool, _ name: String) {
      if !ok { failures.append(name) }
    }
    let ui = UIApplication.shared
    let app = ui.delegate as! AppDelegate
    let data = Data("answer".utf8)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
    try data.write(to: file)
    defer { try? FileManager.default.removeItem(at: folder) }
    _ = try await Intent().callTool(1, 2, 3, ToolArguments())
    let first = app.pendingSession!
    check(engine.kept == data, "cold kept read")
    for (name, value) in [("note.values", "1"), ("list.rows", "Book")] {
      let saved = try? Data(contentsOf: folder.appendingPathComponent(name))
      check(saved == Data(value.utf8), name)
    }
    check(WidgetCenter.shared.kinds == ["note", "list"] && engine.frames.isEmpty, "reload")
    ui.connectedScenes = [SceneDelegate(), SceneDelegate()]
    check(toolHost() == nil, "multiple scenes")
    ui.connectedScenes = []
    let screen = ScreenController()
    screen.open("/note")
    check(screen.restorationActivity == nil, "explicit URL overrides restoration")
    let frame = CGRect(x: 0, y: 0, width: 480, height: 320)
    check(app.windowlessSession() === first && app.count == 1, "reuse")
    check(adoptPendingSession(AppDelegate(), frame) == nil, "other app")
    check(adoptPendingSession(app, frame) === first && first.frame == frame, "handoff")
    check(adoptPendingSession(app, frame) == nil, "second handoff")
    first.transport = TransportOwner()
    check(
      openAppSession(first, raw, screen.location, launching: true) && engine.url == "/note",
      "launch address")
    first.take()
    if first.viewport != frame.size {
      first.viewport = frame.size
      first.take()
    }
    check(engine.sizes == [frame.size] && engine.frames == [frame.size], "one frame at window size")
    for startup in [UIApplication.Startup.origin, .account, .canvas] {
      ui.startup = startup
      ui.requests = 0
      do { _ = try await Intent().callTool(1, 2, 3, ToolArguments()) } catch {}
      check(ui.requests == 1 && app.pendingSession == nil, "foreground continuation for \(startup)")
    }
    if !failures.isEmpty {
      print(failures)
      exit(1)
    }
  }
}
