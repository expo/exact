import Security
import SwiftUI

@MainActor final class Editor: NSView {
  private(set) var session: UnsafeMutableRawPointer?
  private let snapshot = exact_snapshot_create()!
  private var placed: CGSize
  private var bodySize: Float
  private(set) var height: CGFloat = 0
  weak var surface: ExactSceneSurface?

  init(width: CGFloat, font: Float = 17) {
    placed = CGSize(width: width, height: 600)
    bodySize = font
    super.init(frame: CGRect(origin: .zero, size: placed))
    let plan = try! Data(contentsOf: URL(fileURLWithPath: scenePlan))
    session = plan.withUnsafeBytes {
      exact_session_create(
        $0.bindMemory(to: UInt8.self).baseAddress, $0.count, 1, Float(width), 600, font,
        { bytes, count, size, width, metrics in
          let text = String(
            decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
          let font = NSFont.systemFont(ofSize: CGFloat(size))
          let attributes = [NSAttributedString.Key.font: font]
          let limit =
            width == 0
            ? text.split(separator: " ").map {
              (String($0) as NSString).size(withAttributes: attributes).width
            }.max() ?? 0
            : width.isFinite ? CGFloat(width) : .greatestFiniteMagnitude
          let fit = (text as NSString).boundingRect(
            with: CGSize(width: limit, height: .greatestFiniteMagnitude),
            options: .usesLineFragmentOrigin, attributes: attributes)
          metrics?.pointee = ExactSceneMetrics(
            width: Float(fit.width), height: Float(fit.height), baseline: Float(font.ascender))
        }, exact_links_create())
    }
    exact_session_keep_turns(session)
    precondition(exact_session_open(session, [47], 1))
    apply()
  }

  required init?(coder: NSCoder) { fatalError() }

  var turns: Data {
    let step = Array(#"{"inspect":true}"#.utf8)
    var count = 0
    let bytes = exact_session_drive(session, step, step.count, &count)!
    return Data(bytes: bytes, count: count)
  }

  func close() {
    exact_snapshot_free(snapshot)
    exact_session_free(session)
    session = nil
  }

  override func layout() {
    super.layout()
    if bounds.size != placed { resize(font: bodySize) }
  }

  func resize(font: Float) {
    placed = bounds.size
    bodySize = font
    precondition(exact_session_resize(session, Float(placed.width), Float(placed.height), font))
    _ = exact_session_run(session)
    apply()
  }

  private func apply() {
    while let revision = exact_session_take(session) {
      defer { exact_revision_release(revision) }
      precondition(exact_snapshot_apply(snapshot, revision))
      let header = exact_revision_header(revision)!.pointee
      var shown = ExactSceneAcknowledgement(
        session: header.session, revision: header.revision, generation: header.generation)
      precondition(exact_session_acknowledge(session, &shown))
      var count = 0
      let nodes = exact_snapshot_all(snapshot, &count)!
      let root = (0..<count).map { nodes[$0] }.first { exact_snapshot_parent(snapshot, $0) <= 0 }!
      height = CGFloat(exact_snapshot_node(snapshot, root)!.pointee.height)
      surface?.settled()
      _ = exact_session_run(session)
    }
  }
}

@main @MainActor struct MacSceneProbe {
  static func main() {
    _ = NSApplication.shared
    let editor = Editor(width: 260)
    defer { editor.close() }
    let surface = ExactSceneSurface(view: editor) { [weak editor] in editor?.session }
    editor.surface = surface
    let window = NSWindow(
      contentRect: editor.frame, styleMask: .titled, backing: .buffered, defer: false)
    window.contentView = editor
    let field = NSTextField(frame: CGRect(x: 10, y: 100, width: 200, height: 24))
    field.stringValue = "Half typed"
    editor.addSubview(field)
    let scroll = NSScrollView(frame: CGRect(x: 0, y: 0, width: 200, height: 80))
    scroll.documentView = NSView(frame: editor.bounds)
    editor.addSubview(scroll)
    window.orderFront(nil)
    precondition(window.makeFirstResponder(field))
    scroll.contentView.scroll(to: CGPoint(x: 0, y: 40))
    let offset = scroll.contentView.bounds.origin
    precondition(offset.y > 0 && field.currentEditor() != nil)
    var changes = 0
    let observer = surface.objectWillChange.sink { changes += 1 }
    defer { observer.cancel() }
    func fresh(_ width: CGFloat, font: Float = 17) -> CGFloat {
      let other = Editor(width: width, font: font)
      defer { other.close() }
      let scale = window.backingScaleFactor
      return ceil(other.height * scale) / scale
    }
    let turns = editor.turns
    let placed = editor.bounds
    let ideal = surface.measure(width: nil)!
    let least = surface.measure(width: 0)!
    let narrow = surface.measure(width: 180)!
    let wide = surface.measure(width: 320)!
    print(ideal, least, narrow, wide)
    for answer in [ideal, least, narrow, wide] {
      precondition(answer.height == fresh(answer.width))
    }
    precondition(narrow.height > wide.height && least.width > 0 && least.width < 180)
    precondition(editor.turns == turns)
    precondition(editor.bounds == placed && placed.width == 260)
    precondition(
      window.firstResponder === field.currentEditor() && field.stringValue == "Half typed")
    precondition(
      scroll.contentView.bounds.origin == offset && exact_session_take(editor.session) == nil)
    surface.settled()
    precondition(changes == 0)
    let host = NSHostingView(
      rootView: VStack { ExactSceneView(surface: surface) }.frame(width: 180))
    window.contentView = host
    func checkPlacement(_ expected: CGSize) {
      host.setFrameSize(host.fittingSize)
      host.layoutSubtreeIfNeeded()
      print("Placed", editor.bounds.size, editor.height)
      precondition(editor.bounds.size == expected && abs(editor.height - expected.height) < 1)
    }
    checkPlacement(narrow)
    precondition(changes == 0)
    editor.resize(font: 28)
    surface.settled()
    let larger = surface.measure(width: 180)!
    print(larger, changes)
    precondition(
      changes == 1 && larger.height > narrow.height && larger.height == fresh(180, font: 28))
    checkPlacement(larger)
  }
}
