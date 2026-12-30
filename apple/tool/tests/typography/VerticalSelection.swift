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

struct ExactSceneMenuCommand { let flags: UInt32 = 0 }
extension SceneTable { static let menucommand = SceneTable.markdownruns }
extension ExactSceneNode {
  var node: UInt32 { 1 }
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
  func node(_ id: UInt32) -> ExactSceneNode? { ExactSceneNode(kind: SceneKind.text.rawValue) }
  func children(_ id: UInt32) -> [UInt32] { [] }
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
  func runPosted(shown: Bool, completion: (Bool) -> Void) { completion(true) }
  func labelInk(_ ink: ExactSceneTextColour?) -> UIColor { .black }
}

private final class MenuProbe: NSObject, UITextViewDelegate {
  func textView(
    _ view: UITextView, editMenuForTextIn range: NSRange, suggestedActions: [UIMenuElement]
  ) -> UIMenu? {
    guard range == NSRange(1..<7) else { return nil }
    return UIMenu(children: suggestedActions + [UIAction(title: "Save word") { _ in }])
  }
}

extension MultilineLineHeightMain {
  static func verticalSelection() {
    let host = SessionView()
    let scene = host.snapshot!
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
    reader.delegate!.textViewDidChangeSelection?(reader)
    let deadline = Date(timeIntervalSinceNow: 2)
    while host.accessibilityValue == nil && Date() < deadline {
      RunLoop.main.run(mode: .default, before: deadline)
    }
    let report = host.accessibilityValue ?? ""
    let fields = report.split(separator: "\n").first?.split(separator: " ") ?? []
    check(
      report.hasPrefix("1 7 none change ") && report.hasSuffix("\n今日は、AB") && fields.count == 12
        && Double(fields[4]) == 72 && Double(fields[8]) == 48, "selectionchange \(report)")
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
    let probe = MenuProbe()
    reader.delegate = probe
    let menu: UIEditMenuInteractionDelegate = drag
    let actions = menu.editMenuInteraction?(
      UIEditMenuInteraction(delegate: menu),
      menuFor: UIEditMenuConfiguration(identifier: nil, sourcePoint: .zero),
      suggestedActions: [UIAction(title: "Copy") { _ in }])
    check(actions?.children.map(\.title) == ["Copy", "Save word"], "drag menu")
    scene.insets = ExactSceneFieldInsets(right: 6)
    turn(true)
    turn(false)
    check(reader.textContainerInset.top == 8 && reader.textContainerInset.right == 6, "padding")
    print("SELECTION_PASSED")
    exit(0)
  }

  static func checkRuns(_ host: SessionView, _ frame: CGRect, _ boxes: [CGRect]) {
    let window = UIWindow(frame: UIScreen.main.bounds)
    window.addSubview(host)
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
