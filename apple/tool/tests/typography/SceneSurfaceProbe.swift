import Security
import SwiftUI

/// Shows a padded column of a title, a field and the window's width, and resizes its session as it is placed.
final class SceneProbe: UIView {
  let title = UILabel()
  let field = UITextField()
  private(set) var raw: UnsafeMutableRawPointer?
  private(set) lazy var surface = ExactSceneSurface(view: self) { [weak self] in self?.raw }
  private let snapshot = exact_snapshot_create()!
  private var size: CGSize
  private var root: UInt32 = 0
  private(set) var font: Float = 17

  init(_ size: CGSize, empty: Bool = false) {
    self.size = size
    super.init(frame: CGRect(origin: .zero, size: size))
    title.numberOfLines = 0
    addSubview(title)
    addSubview(field)
    let plan = try! Data(contentsOf: URL(fileURLWithPath: empty ? emptyPlan : scenePlan))
    raw = plan.withUnsafeBytes {
      exact_session_create(
        $0.bindMemory(to: UInt8.self).baseAddress, $0.count, 1, Float(size.width),
        Float(size.height), font,
        { bytes, count, size, width, metrics in
          let text = String(
            decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
          let label = UILabel()
          label.numberOfLines = 0
          label.font =
            UIFont(name: "ExchequerMono-Regular", size: CGFloat(size))
            ?? .systemFont(ofSize: CGFloat(size))
          label.text = text
          func fitted(_ width: CGFloat) -> CGSize {
            label.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude))
          }
          // UILabel reads a width of 0 as no limit. The least width is that of the longest word.
          var limit = width.isFinite ? CGFloat(width) : .greatestFiniteMagnitude
          if width == 0 {
            for word in text.split(separator: " ") {
              label.text = String(word)
              limit = max(limit, fitted(.greatestFiniteMagnitude).width)
            }
            label.text = text
          }
          let fit = fitted(limit)
          metrics?.pointee = ExactSceneMetrics(
            width: Float(fit.width), height: Float(fit.height), baseline: Float(label.font.ascender)
          )
        }, exact_links_create())
    }
    exact_session_keep_turns(raw)
    precondition(exact_session_open(raw, [47], 1))
    if !empty { apply() }
  }

  required init?(coder: NSCoder) { fatalError() }

  func close() {
    exact_session_free(raw)
    raw = nil
  }

  /// Whether the session had a revision to show.
  @discardableResult func apply() -> Bool {
    guard let revision = exact_session_take(raw) else { return false }
    defer { exact_revision_release(revision) }
    precondition(exact_snapshot_apply(snapshot, revision))
    let header = exact_revision_header(revision)!.pointee
    var shown = ExactSceneAcknowledgement(
      session: header.session, revision: header.revision, generation: header.generation)
    precondition(exact_session_acknowledge(raw, &shown))
    var count = 0
    let nodes = exact_snapshot_all(snapshot, &count)!
    root = (0..<count).map { nodes[$0] }.first { exact_snapshot_parent(snapshot, $0) <= 0 }!
    title.text = text(0)
    title.font =
      UIFont(name: "ExchequerMono-Regular", size: CGFloat(font))
      ?? .systemFont(ofSize: CGFloat(font))
    title.frame = frame(child(0))
    field.frame = frame(child(1))
    surface.settled()
    return true
  }

  var height: CGFloat { frame(root).height }
  var windowWidth: String { text(2) }

  /// The record of the turns that the session has run.
  var turns: String {
    let step = Array(#"{"inspect":true}"#.utf8)
    var count = 0
    let bytes = exact_session_drive(raw, step, step.count, &count)
    return String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
  }

  func type(_ text: String) {
    let node = exact_snapshot_node(snapshot, child(1))!.pointee
    let revision = exact_snapshot_header(snapshot)!.pointee.revision
    var target = ExactSceneTarget(
      revision: revision, node: node.node, generation: node.generation)
    let bytes = Array(text.utf8)
    precondition(exact_session_text(raw, &target, bytes, bytes.count))
    turn()
  }

  func resize(_ size: CGSize, font: Float) {
    (self.size, self.font) = (size, font)
    precondition(exact_session_resize(raw, Float(size.width), Float(size.height), font))
    turn()
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    if bounds.size != size { resize(bounds.size, font: font) }
  }

  private func turn() {
    _ = exact_session_run(raw)
    while apply() { _ = exact_session_run(raw) }
  }

  private func child(_ index: Int) -> UInt32 {
    var count = 0
    let children = exact_snapshot_children(snapshot, root, &count)!
    return children[index]
  }

  private func text(_ index: Int) -> String {
    var count = 0
    let bytes = exact_snapshot_text(snapshot, child(index), &count)
    return String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
  }

  private func frame(_ node: UInt32) -> CGRect {
    let node = exact_snapshot_node(snapshot, node)!.pointee
    return CGRect(
      x: CGFloat(node.x), y: CGFloat(node.y), width: CGFloat(node.width),
      height: CGFloat(node.height))
  }
}

@main struct SceneSurfaceProbe {
  @MainActor static func main() {
    var failures = 0
    func check(_ ok: Bool, _ name: String) {
      if !ok {
        print("Failed", name)
        failures += 1
      }
    }
    let live = CGSize(width: 260, height: 600)
    let view = SceneProbe(live)
    let surface = view.surface
    var changes = 0
    let observer = surface.objectWillChange.sink { changes += 1 }
    defer { observer.cancel() }
    let window = UIWindow(frame: CGRect(origin: .zero, size: live))
    let owner = UIViewController()
    window.rootViewController = owner
    owner.view.addSubview(view)
    window.makeKeyAndVisible()
    view.field.text = "Half typed"
    check(view.field.becomeFirstResponder(), "focus")
    let scale = max(1, view.traitCollection.displayScale)

    func separate(_ width: CGFloat) -> CGFloat {
      let other = SceneProbe(CGSize(width: width, height: live.height))
      if other.font != view.font {
        other.resize(CGSize(width: width, height: live.height), font: view.font)
      }
      other.type(view.title.text!)
      defer { other.close() }
      return ceil(other.height * scale) / scale
    }
    /// SwiftUI can round a size up to the next pixel.
    func same(_ a: CGSize?, _ b: CGSize?) -> Bool {
      guard let a, let b else { return false }
      return max(abs(a.width - b.width), abs(a.height - b.height)) < 1.01 / scale
    }
    let placed = (view.title.frame, view.field.frame, view.windowWidth)
    let turns = view.turns
    let ideal = surface.measure(width: nil)!
    let least = surface.measure(width: 0)!
    var heights: [CGFloat] = []
    for width in [ideal.width, 180, 320] {
      let size = surface.measure(width: width)!
      check(size == CGSize(width: width, height: separate(width)), "\(width)")
      heights.append(size.height)
    }
    print(ideal, least, heights, view.windowWidth)
    check(ideal.width > 320 && ideal.height == heights[0], "ideal")
    check(least.width > 0 && least.width < 180 && least.height > heights[1], "minimum")
    check(heights[0] < heights[2] && heights[2] < heights[1], "three heights")
    check(surface.measure(width: .nan) == nil && surface.measure(width: -1) == nil, "invalid")
    for width in [CGFloat.greatestFiniteMagnitude, .leastNonzeroMagnitude] {
      let answer = surface.measure(width: width)
      print("Extreme", width, answer as Any)
      check(answer == nil, "unrepresentable width")
    }
    check(exact_session_take(view.raw) == nil, "no revision")
    check(view.turns == turns, "no turn")
    check(view.bounds.size == live, "size")
    check(view.field.isFirstResponder && view.field.text == "Half typed", "kept focus")
    check(placed == (view.title.frame, view.field.frame, view.windowWidth), "placed frames")
    surface.settled()
    check(changes == 0, "nothing changed")

    // Longer content, then larger type at the same width.
    let before = surface.measure(width: 180)!
    view.type("A second title, which is a good deal longer than the one that it replaces")
    check(changes == 1, "one change for new content")
    let edited = surface.measure(width: 180)!
    check(edited.height > before.height && edited.height == separate(180), "new content")
    view.resize(live, font: 28)
    check(changes == 2, "one change for larger type")
    let enlarged = surface.measure(width: 180)!
    print(
      "At 180 points, original, edited and larger type", before.height, edited.height,
      enlarged.height)
    check(enlarged.height > edited.height && enlarged.height == separate(180), "larger type")
    check(view.field.isFirstResponder, "focus after changes")

    guard #available(iOS 16.4, *) else { exit(1) }
    let host = UIHostingController(rootView: ExactSceneView(surface: surface))
    host.safeAreaRegions = []
    func fit(_ width: CGFloat) -> CGSize {
      host.sizeThatFits(in: CGSize(width: width, height: .infinity))
    }
    check(same(fit(180), enlarged), "SwiftUI fit")
    check(same(fit(.infinity), surface.measure(width: nil)), "SwiftUI ideal")
    window.rootViewController = host
    window.frame.size.width = 180
    func isPlaced() -> Bool {
      let deadline = Date().addingTimeInterval(3)
      func matches() -> Bool {
        let size = surface.measure(width: 180)!
        return same(view.bounds.size, size) && size.height - view.height < 1 / scale
      }
      while !matches() && Date() < deadline {
        _ = RunLoop.main.run(mode: .default, before: deadline)
      }
      print("Placement", view.bounds.size, surface.measure(width: 180)!, view.height)
      return matches()
    }
    check(isPlaced(), "placement")
    check(view.windowWidth == "180" && view.turns != turns, "the placed width runs a turn")
    let tall = view.bounds.height
    view.type("Short")
    check(isPlaced() && view.bounds.height < tall, "placement of new content")
    let empty = SceneProbe(live, empty: true)
    for width: CGFloat? in [nil, 0] {
      let answer = empty.surface.measure(width: width)
      print("Empty", width as Any, answer as Any)
      check(answer == .zero, "open empty scene")
    }
    empty.close()

    let sample = SceneProbe(live)
    var updates = 0
    let onChange = sample.surface.objectWillChange.sink { updates += 1 }
    defer { onChange.cancel() }
    let first = sample.surface.measure(width: nil)
    for _ in 0..<9 { _ = sample.surface.measure(width: .nan) }
    sample.type("Short")
    let short = sample.surface.measure(width: nil)
    check(first != short && updates == 1, "invalid proposals keep the ideal size")
    for width in 400...410 { _ = sample.surface.measure(width: CGFloat(width)) }
    let previous = updates
    sample.type("Same height, different width")
    check(updates == previous + 1, "resizing keeps the ideal size")
    let old = sample.surface.measure(width: nil)
    let placedBefore = sample.surface.measure(width: live.width)
    let prior = updates
    let url = URL(fileURLWithPath: fontFile)
    check(CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil), "register font")
    check(exact_session_fonts_changed(sample.raw), "font reflow")
    check(sample.apply(), "font revision")
    sample.surface.settled()
    let fresh = SceneProbe(live)
    fresh.type(sample.title.text!)
    let expected = fresh.surface.measure(width: nil)
    let measured = sample.surface.measure(width: nil)
    print("Font", old as Any, measured as Any, expected as Any, updates - prior)
    check(old != expected && measured == expected, "registered font metrics")
    let placedAfter = sample.surface.measure(width: live.width)
    check(
      placedAfter != placedBefore && placedAfter == fresh.surface.measure(width: live.width),
      "registered font at the same width")
    check(sample.height == fresh.height, "registered font placement")
    check(updates == prior + 1, "one change for registered font")
    fresh.close()
    sample.close()
    view.close()
    check(surface.measure(width: 180) == nil, "closed")
    exit(failures == 0 ? 0 : 1)
  }
}
