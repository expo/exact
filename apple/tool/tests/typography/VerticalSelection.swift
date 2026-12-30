import UIKit

enum SceneFlag {
  static let disabled: UInt32 = 1
  static let pressable: UInt32 = 2
  static let editable: UInt32 = 4
  static let scrolls: UInt32 = 8
}

struct ExactSceneNativeDecision {
  var request: UInt64 = 1
  var node: UInt32 = 1
  var generation: UInt32 = 1
}
func exact_session_native_decision(_ session: Int, _ answer: inout ExactSceneNativeDecision) -> Bool
{ true }

extension ExactSceneNode {
  var width: Float { 1 }
  var height: Float { 1 }
}
func exact_snapshot_side_text(_ raw: Int, _ table: UInt32, _ id: UInt64, _ bytes: Int) -> String {
  "9:selection"
}
extension Snapshot {
  var raw: Int { 0 }
  func stringBytes(_ read: (Int) -> String) -> String { read(0) }
  func acceptsTarget(_ id: UInt32, generation: UInt32) -> Bool { true }
  func name(_ id: UInt32) -> String { "Save word" }
  func node(_ id: UInt32) -> ExactSceneNode? {
    ExactSceneNode(node: id, kind: id == 3 ? SceneKind.button.rawValue : SceneKind.text.rawValue)
  }
  func children(_ id: UInt32) -> [UInt32] { id == 0 ? [1, 3] : [] }
  func inCommandPresentation(_ host: SessionView?, _ id: UInt32) -> Bool { true }
  func nativeTarget(_ id: UInt32) -> UInt32? { id }
  func inert(_ id: UInt32) -> Bool { false }
}

enum Event { case selectionchange }
extension SessionView {
  func dispatchPress(_ id: UInt32, generation: UInt32, snapshot: Snapshot) {}
  var session: Int? { 1 }
  func postNativeInput(_ target: UInt32, _ event: Event, request: UInt64, value: String) -> Bool {
    accessibilityValue = value
    return true
  }
  func runPosted(shown: Bool, completion: @escaping (Bool) -> Void) {
    snapshot?.acknowledge = { completion(true) }
  }
  func labelInk(_ ink: ExactSceneTextColour?) -> UIColor { .black }
}

final class ReaderWindow: UIResponder, UIApplicationDelegate {
  func application(
    _ application: UIApplication, configurationForConnecting session: UISceneSession,
    options: UIScene.ConnectionOptions
  ) -> UISceneConfiguration {
    let config = UISceneConfiguration(name: nil, sessionRole: session.role)
    config.delegateClass = ReaderScene.self
    return config
  }
}

final class ReaderScene: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?
  func sceneDidBecomeActive(_ scene: UIScene) {
    let window = UIWindow(windowScene: scene as! UIWindowScene)
    window.rootViewController = UIViewController()
    self.window = window
    window.makeKeyAndVisible()
    MultilineLineHeightMain.verticalSelection(window)
  }
}

extension MultilineLineHeightMain {
  static func verticalSelection(_ window: UIWindow) {
    let host = SessionView(frame: window.bounds)
    window.rootViewController!.view.addSubview(host)
    let scene = host.snapshot!
    scene.menuButton = ExactSceneMenuCommand()
    host.font = .systemFont(ofSize: 20)
    scene.words = "「今日は、ABCを読む。」"
    scene.style = ExactSceneTextStyle(line_height_set: 1, line_height: 24)
    let type = selectableParagraphType(host, 1, UILabel.self) as! SelectableParagraph.Type
    let reader = type.init()
    host.views[1] = reader
    host.addSubview(reader)
    reader.frame = CGRect(x: 0, y: 0, width: 96, height: 130)
    let range = NSRange(1..<7)
    func turn(_ vertical: Bool) {
      scene.style.decoration = vertical ? 4 : 0
      applySelectableParagraph(host, 1, reader)
      reader.layoutIfNeeded()
      check(reader.text == scene.words, "reading order")
    }
    turn(false)
    let original = NSAttributedString(attributedString: reader.textStorage)
    check(reader.becomeFirstResponder(), "reader focus")
    reader.selectedRange = range
    turn(true)
    check(reader.selectedRange == range, "selection after turn")
    let selection = reader.selectedTextRange!
    let rects = reader.selectionRects(for: selection)
    check(rects.count == 2 && rects.allSatisfy { $0.isVertical }, "two vertical selection rects")
    let boxes = rects.map(\.rect)
    check(
      boxes[0].minX == 72 && boxes[1].minX == 48 && boxes.allSatisfy { $0.width == 24 },
      "column positions \(boxes)")
    check(rects[0].containsStart && rects[1].containsEnd, "selection handles")
    reader.selectedRange = NSRange(1..<3)
    let start = reader.closestPosition(to: CGPoint(x: boxes[0].minX, y: boxes[0].minY + 0.5))!
    check(
      reader.offset(from: reader.beginningOfDocument, to: start) == 1, "left edge of first column")
    let drag = reader.gestureRecognizers!.compactMap { $0 as? ColumnDrag }.first!
    check(drag.begin(at: CGPoint(x: 82, y: 56)), "end handle")
    drag.extend(to: CGPoint(x: 84, y: 76))
    check(reader.selectedRange == NSRange(1..<4), "drag down")
    drag.extend(to: CGPoint(x: 60, y: 26))
    check(reader.selectedRange == range, "column drag \(reader.selectedRange) \(boxes)")
    check(reader.text(in: reader.selectedTextRange!) == "今日は、AB", "lookup text")
    drag.finish()
    func dragMenu() -> UIEditMenuInteraction? {
      reader.interactions.compactMap { $0 as? UIEditMenuInteraction }.first { $0.delegate === drag }
    }
    let deadline = Date(timeIntervalSinceNow: 2)
    while scene.acknowledge == nil && Date() < deadline {
      RunLoop.main.run(mode: .default, before: deadline)
    }
    let report = host.accessibilityValue ?? ""
    let fields = report.split(separator: "\n").first?.split(separator: " ") ?? []
    check(
      report.hasPrefix("1 7 none change ") && report.hasSuffix("\n今日は、AB") && fields.count == 12
        && Double(fields[4]) == 72 && Double(fields[8]) == 48, "selectionchange \(report)")
    check(dragMenu() == nil, "menu opened before delivery")
    scene.acknowledge?()
    scene.acknowledge = nil
    guard let menu = dragMenu() else {
      check(false, "menu missing after delivery")
      return
    }
    let actions = menu.delegate?.editMenuInteraction?(
      menu,
      menuFor: UIEditMenuConfiguration(identifier: nil, sourcePoint: .zero),
      suggestedActions: [UIAction(title: "Copy") { _ in }])
    check(actions?.children.map(\.title) == ["Copy", "Save word"], "drag menu")
    reader.copy(nil)
    check(
      UIPasteboard.general.string == "今日は、AB",
      "column copy \(String(describing: UIPasteboard.general.string))")
    turn(false)
    check(
      reader.selectedRange == range && original.isEqual(to: reader.textStorage),
      "horizontal restoration")
    turn(true)
    check(reader.selectedRange == range, "restored selection")
    checkRuns(host, reader.frame, boxes)
    scene.insets = ExactSceneFieldInsets(right: 6)
    turn(true)
    turn(false)
    let plain = SelectableParagraph()
    applySelectableParagraph(host, 1, plain)
    check(host.textInsets(1).right == 6, "fixture padding")
    check(
      reader.textContainerInset == plain.textContainerInset,
      "padding \(reader.textContainerInset) vs \(plain.textContainerInset)")

    scene.insets = nil
    scene.words =
      "The quick brown fox jumps over the lazy dog, then it runs along the river until the evening."
    host.font = .systemFont(ofSize: 17)
    scene.style = ExactSceneTextStyle(line_height_set: 1, line_height: 22.95)
    host.addSubview(plain)
    for (width, limit, expected): (CGFloat, UInt32, Int) in [(300, 0, 3), (240, 0, 4), (300, 2, 2)]
    {
      scene.style.clamp = limit
      applySelectableParagraph(host, 1, plain)
      plain.frame = CGRect(x: 0, y: 0, width: width, height: 68.84)
      plain.layoutIfNeeded()
      let layout = plain.textLayoutManager!
      layout.ensureLayout(for: layout.documentRange)
      let lines = layout.textLayoutFragment(for: layout.documentRange.location)!.textLineFragments
      check(lines.count == expected, "\(lines.count) lines in \(plain.bounds) with limit \(limit)")
    }

    checkWrapping(host, plain)
    print("SELECTION_PASSED")
    exit(0)
  }

  static func checkWrapping(_ host: SessionView, _ reader: SelectableParagraph) {
    let scene = host.snapshot!
    scene.style = ExactSceneTextStyle()
    let original = reader.textLayoutManager!.delegate
    let reference = UITextView()
    reference.textContainerInset = .zero
    reference.textContainer.lineFragmentPadding = 0
    func lines(_ view: UITextView) -> [String] {
      view.layoutIfNeeded()
      var lines = [String]()
      view.textLayoutManager!.enumerateTextLayoutFragments(from: nil, options: [.ensuresLayout]) {
        fragment in
        for line in fragment.textLineFragments {
          let text = (view.text as NSString).substring(with: line.characterRange)
          lines.append(text.replacingOccurrences(of: "\u{2060}", with: ""))
        }
        return true
      }
      return lines
    }
    for words in [
      "The recipe is in Recipes/Breakfast/PancakesWithBlueberries.txt",
      "Visit https://example.com/Recipes/Breakfast/Blueberries",
      "「今日は、朝ごはんにパンケーキを作ります。」",
      "PancakesWithBlueberriesAndMapleSyrupForBreakfast",
    ] {
      scene.words = words
      for white in [SceneKernelWhiteSpace.prewrap, .normal] {
        scene.style.whitespace = white.rawValue
        applySelectableParagraph(host, 1, reader)
        reader.selectedRange = NSRange(location: 0, length: words.utf16.count)
        check(reader.text(in: reader.selectedTextRange!) == words, "selection source")
        reference.attributedText =
          white == .prewrap ? prewrappedLayout(reader.attributedText) : reader.attributedText
        for width: CGFloat in [280, 220, 160] {
          reader.frame = CGRect(x: 0, y: 0, width: width, height: 400)
          let size = reader.bounds.size
          let measured = CGFloat(
            measure(
              words, fontSize: 17, lineHeight: nil, width: Float(width), whitespace: white.rawValue
            ).height)
          let drawn = reader.sizeThatFits(size).height
          reference.frame = reader.frame
          let expected = lines(reference)
          let actual = lines(reader)
          check(
            actual == expected, "breaks at \(width) \(white) expected \(expected) drew \(actual)")
          check(
            abs(measured - drawn) < 1,
            "\(words) at \(width) \(white) measured \(measured) drew \(drawn)")
        }
      }
    }
    scene.style.whitespace = SceneKernelWhiteSpace.prewrap.rawValue
    scene.words = "release-42 3-7"
    applySelectableParagraph(host, 1, reader)
    check(reader.textLayoutManager!.delegate === original, "hyphens need no join delegate")
    scene.words = "Recipes/Breakfast"
    applySelectableParagraph(host, 1, reader)
    reader.resetForReuse()
    check(reader.textLayoutManager!.delegate === original, "restore delegate on reuse")
  }

  static func checkRuns(_ host: SessionView, _ frame: CGRect, _ boxes: [CGRect]) {
    let label = TypographyLabel(frame: frame)
    host.views[2] = label
    host.addSubview(label)
    gapRuns = [
      GapRun(text: "「今日は、", family: 0, size: 20), GapRun(text: "ABCを読む。」", family: 0, size: 20),
    ]
    defer { gapRuns = [] }
    host.applyLabel(label, 2)
    applyTextSelection(host, 2, label, true)
    guard let view = label.subviews.first(where: { $0 is UITextInput }),
      let input = view as? UITextInput,
      let touch = view.interactions.compactMap({ $0 as? UITextInteraction }).first,
      touch.delegate?.interactionShouldBegin?(touch, at: CGPoint(x: 84, y: 20)) == true,
      let a = input.closestPosition(to: CGPoint(x: 84, y: 19)),
      let b = input.closestPosition(to: CGPoint(x: 60, y: 26)),
      let range = input.textRange(from: a, to: b)
    else {
      check(false, "missing run selection")
      return
    }
    check(input.text(in: range) == "今日は、AB", "run selection")
    check(input.selectionRects(for: range).map(\.rect) == boxes, "run columns")
    input.selectedTextRange = range
    let delegate = SelectionProbe()
    input.inputDelegate = delegate
    for width: CGFloat in [frame.width, 180] {
      for vertical in [false, true] {
        delegate.updated = false
        host.snapshot!.style.decoration = vertical ? 4 : 0
        label.frame.size.width = vertical ? frame.width : width
        host.applyLabel(label, 2)
        applyTextSelection(host, 2, label, true)
        refreshTextSelection(host)
        check(input.selectedTextRange.flatMap { input.text(in: $0) } == "今日は、AB", "run turn")
        check(delegate.updated, "run geometry notification")
        check(input.selectionRects(for: range).first?.isVertical == vertical, "run geometry")
      }
    }
    delegate.updated = false
    label.frame.size.height = 200
    refreshTextSelection(host)
    check(delegate.updated, "vertical height notification")
    check(input.selectedTextRange.flatMap { input.text(in: $0) } == "今日は、AB", "resized range")
    check(input.selectionRects(for: range).count == 1, "resized columns")
  }
}

private final class SelectionProbe: NSObject, UITextInputDelegate {
  var updated = false
  func selectionWillChange(_ input: UITextInput?) {}
  func selectionDidChange(_ input: UITextInput?) { updated = true }
  func textWillChange(_ input: UITextInput?) {}
  func textDidChange(_ input: UITextInput?) {}
  @available(iOS 18.4, *)
  func conversationContext(_ context: UIConversationContext?, didChange input: UITextInput?) {}
}
