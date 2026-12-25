import AppKit

@MainActor final class FileDrag: NSObject, @preconcurrency NSDraggingInfo {
  var draggingDestinationWindow: NSWindow?
  var draggingSequenceNumber = 0
  var draggingSource: Any? { nil }
  var draggingSourceOperationMask = NSDragOperation.copy
  var draggingLocation = NSPoint(x: 10, y: 20)
  let draggingPasteboard = NSPasteboard.withUniqueName()
  var draggedImageLocation: NSPoint { draggingLocation }
  var draggedImage: NSImage? { nil }
  var animatesToDestination = false
  var numberOfValidItemsForDrop = 1
  var draggingFormation = NSDraggingFormation.default
  let springLoadingHighlight = NSSpringLoadingHighlight.none
  func slideDraggedImage(to screenPoint: NSPoint) {}
  override func namesOfPromisedFilesDropped(atDestination dropDestination: URL) -> [String]? { nil }
  func enumerateDraggingItems(
    options: NSDraggingItemEnumerationOptions, for view: NSView?, classes: [AnyClass],
    searchOptions: [NSPasteboard.ReadingOptionKey: Any],
    using block: (NSDraggingItem, Int, UnsafeMutablePointer<ObjCBool>) -> Void
  ) {}
  func resetSpringLoading() {}

  func offer(_ urls: [URL]) {
    draggingSequenceNumber += 1
    draggingPasteboard.clearContents()
    precondition(draggingPasteboard.writeObjects(urls as [NSURL]))
  }
}

struct ExactSceneDropTarget {
  let node: UInt32 = 7
  let type_end = 12
  let drag_enter = 1, drag_over = 1, drag_leave = 1
}
struct ExactSceneHeader { let session = 1, generation = 1, revision = 1 }
struct ExactSceneTarget { let revision: Int, node: UInt32, generation: UInt32 }
struct ExactSceneEffect { let interactive = 1 }
struct Node { var generation: UInt32 = 1, flags: UInt32 = 0 }
enum SceneFlag { static let disabled: UInt32 = 1 }
enum SceneTable: UInt32 { case droptarget, effect }
enum SceneNativeEvent: UInt32 {
  case localenter, localover, localleave, localdrop, localdroppreviewed
}

final class Snapshot {
  let header = ExactSceneHeader()
  let policy = NSData(data: Data("x-exact/file".utf8))
  var raw: Snapshot { self }
  var target: Node? = Node()
  func row<T>(_ id: UInt32, _ table: SceneTable) -> T? {
    table == .droptarget && id == 7 ? ExactSceneDropTarget() as? T : nil
  }
  func node(_ id: UInt32) -> Node? { target }
  func inert(_ id: UInt32) -> Bool { false }
}
func exact_snapshot_side_text(_ scene: Snapshot, _ table: UInt32, _ id: UInt64, _ count: inout Int)
  -> UnsafePointer<UInt8>?
{
  count = scene.policy.length
  return scene.policy.bytes.assumingMemoryBound(to: UInt8.self)
}

final class SceneBoxView: NSView {
  let nodeId: UInt32 = 7
  func enclosingSessionView() -> SessionView? { superview as? SessionView }
}
func macLocalTransfer(_ sender: NSDraggingInfo?) -> LocalLinkTransfer? { nil }
func registerMacFiles(_ view: SessionView, _ files: PickedFiles, _ count: Int) -> Bool { false }
final class SessionView: NSView {
  var views: [UInt32: NSView] = [:]
  var snapshot: Snapshot? = Snapshot()
  var session: SessionView? { self }
  var fileDrops = MacFileDrops()
  var retired = false
  var events: [SceneNativeEvent] = []
  var values: [String] = []
  func activePointerRoot(in window: NSWindow?) -> NSView? { window?.contentView }
  func contentHit(at point: NSPoint) -> NSView? { hitTest(point) }
  func take() {}
}
@MainActor func postAppNativeEvent(
  _ host: SessionView, _ target: ExactSceneTarget, _ kind: UInt32, _ wire: String, _ scene: Snapshot
) -> Bool {
  precondition(target.node == 7)
  host.events.append(SceneNativeEvent(rawValue: kind)!)
  host.values.append(wire)
  return true
}
func flushAppScrollReports(_ host: SessionView, beforeDrop: Bool) -> Bool { true }
func macFieldNodeId(_ view: NSView) -> UInt32? { view is NSTextField ? 8 : nil }
func macScrollDocumentContainer(_ view: NSView) -> NSView? { nil }
func macScrollDocumentNode(_ view: NSView) -> UInt32? { nil }

func copyForTest(_ url: URL, _ destination: URL) throws {
  precondition(!Thread.isMainThread)
  if url.lastPathComponent == "denied" { throw CocoaError(.fileReadNoPermission) }
  try FileManager.default.copyItem(at: url, to: destination)
}

try MainActor.assumeIsolated {
  _ = NSApplication.shared
  let frame = NSRect(x: 0, y: 0, width: 120, height: 100)
  let window = NSWindow(
    contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
  let host = SessionView(frame: frame)
  window.contentView = host
  let box = SceneBoxView(frame: frame)
  host.addSubview(box)
  host.views[7] = box
  let drag = FileDrag()
  drag.draggingDestinationWindow = window
  defer { drag.draggingPasteboard.releaseGlobally() }
  let manager = FileManager.default
  let folder = manager.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  try manager.createDirectory(at: folder, withIntermediateDirectories: false)
  defer { try? manager.removeItem(at: folder) }
  let a = folder.appendingPathComponent("a.txt")
  let b = folder.appendingPathComponent("b.txt")
  let denied = folder.appendingPathComponent("denied")
  for url in [a, b, denied] { try Data(url.lastPathComponent.utf8).write(to: url) }
  @MainActor func accepts(_ commit: Bool = false) -> Bool {
    host.localLinkDrop(drag, commit: commit) == true
  }
  drag.offer([a])
  precondition(accepts())
  precondition(host.events == [.localenter, .localover])
  precondition(host.values.allSatisfy { $0.hasPrefix("Files\n") && $0.hasSuffix("\n") })
  let other = SessionView(frame: frame)
  let second = NSWindow(
    contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
  second.contentView = other
  let sibling = SceneBoxView(frame: frame)
  other.addSubview(sibling)
  other.views[7] = sibling
  drag.draggingDestinationWindow = second
  precondition(other.localLinkDrop(drag, commit: false) == true)
  other.exitLocalDrag(drag)
  precondition(other.events.last == .localleave && host.events.last == .localover)
  drag.draggingDestinationWindow = window
  host.exitLocalDrag(drag)
  precondition(host.events.last == .localleave)
  let editor = NSTextField(frame: frame)
  box.addSubview(editor)
  precondition(host.localLinkDrop(drag, commit: false) == nil)
  precondition(host.localLinkDrop(drag, commit: true) == nil)
  editor.removeFromSuperview()
  let before = host.events
  for urls in [[folder], [b, folder]] {
    drag.offer(urls)
    precondition(!accepts() && !accepts(true) && host.events == before)
  }
  drag.offer([a])
  precondition(accepts())
  drag.draggingSourceOperationMask = []
  precondition(!accepts(true) && host.events.last == .localleave)
  drag.draggingSourceOperationMask = .copy

  @MainActor func waitFor(_ done: () -> Bool) {
    let deadline = Date(timeIntervalSinceNow: 5)
    while !done() {
      precondition(Date() < deadline, "Timed out waiting for file delivery")
      RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
    }
  }
  @MainActor func release(_ urls: [URL]) {
    drag.offer(urls)
    precondition(accepts() && accepts(true))
    host.draggingEnded(drag)
  }
  @MainActor func drops() -> [String] {
    waitFor { host.events.last == .localdroppreviewed }
    let wire = host.values.last!.split(separator: "\n", maxSplits: 5)
    let fields = wire[5].components(separatedBy: "\0")
    return stride(from: 0, to: fields.count, by: 4).map { fields[$0] }
  }
  let temporary = folder.appendingPathComponent("example.app")
  host.fileDrops = MacFileDrops(root: temporary)
  let picked = temporary.appendingPathComponent("picked")
  func selections() throws -> [String] { try manager.contentsOfDirectory(atPath: picked.path) }
  func contents(_ path: String) throws -> String {
    precondition(path.hasPrefix("app:/tmp/picked/"))
    let copy = temporary.appendingPathComponent(String(path.dropFirst("app:/tmp/".count)))
    return try String(contentsOf: copy, encoding: .utf8)
  }

  release([a, denied])
  waitFor { host.events.last == .localleave }
  let partial = try selections()
  precondition(partial.isEmpty && !host.events.contains(.localdroppreviewed))

  release([a])
  let first = try drops().map(contents)
  precondition(first == ["a.txt"])
  release([b, a])
  let ordered = try drops().map(contents)
  precondition(ordered == ["b.txt", "a.txt"])

  let large = folder.appendingPathComponent("large")
  try Data().write(to: large)
  let file = try FileHandle(forWritingTo: large)
  try file.truncate(atOffset: 64 * 1024 * 1024)
  try file.close()
  release([large])
  host.views[7] = nil
  box.removeFromSuperview()
  waitFor { host.events.last == .localleave }
  let kept = try selections()
  precondition(kept.count == 2 && host.events.filter { $0 == .localdroppreviewed }.count == 2)
  host.fileDrops.close()
  let remaining = try selections()
  precondition(remaining.isEmpty)
}
