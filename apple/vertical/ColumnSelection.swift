import CoreText
import UIKit

private final class ColumnRect: UITextSelectionRect {
  let box: CGRect
  let first, last: Bool
  init(_ box: CGRect, _ first: Bool, _ last: Bool) {
    self.box = box
    self.first = first
    self.last = last
  }
  override var rect: CGRect { box }
  override var containsStart: Bool { first }
  override var containsEnd: Bool { last }
  override var isVertical: Bool { true }
  override var writingDirection: NSWritingDirection { .leftToRight }
}

@MainActor func columnSelection(_ label: UILabel) -> ColumnLayout? {
  guard let label = label as? PlainTypographyLabel else { return nil }
  return ColumnLayout(label)
}

extension ColumnLayout {
  var string: NSString { text.string as NSString }
  private var step: CGFloat { layout.pitch + layout.gap }

  private func origin(_ line: CTLine) -> CGFloat {
    rect.minY + CTLineGetPenOffsetForFlush(line, flush, rect.height)
  }

  func index(_ point: CGPoint) -> Int {
    let distance = rect.maxX - point.x + layout.gap / 2
    let last = layout.lines.count - 1
    // UIKit recovers the fixed end of a drag at the left edge of its rectangle.
    // Include that edge in the column on the right.
    let column = step > 0 ? Int(min(CGFloat(last), max(0, ceil(distance / step) - 1))) : 0
    let line = layout.lines[column]
    let p = CGPoint(x: point.y - origin(line), y: 0)
    let i = CTLineGetStringIndexForPosition(line, p)
    guard i != kCFNotFound, i < string.length else { return string.length }
    let cluster = string.rangeOfComposedCharacterSequence(at: i)
    if i == cluster.location { return i }
    let start = CTLineGetOffsetForStringIndex(line, cluster.location, nil)
    let end = CTLineGetOffsetForStringIndex(line, NSMaxRange(cluster), nil)
    return abs(p.x - start) < abs(p.x - end) ? cluster.location : NSMaxRange(cluster)
  }

  func rectangles(_ range: NSRange) -> [CGRect] {
    var boxes: [CGRect] = []
    for (index, line) in layout.lines.enumerated() {
      let span = CTLineGetStringRange(line)
      let end = span.location + span.length
      let start = max(span.location, range.location)
      let stop = min(end, NSMaxRange(range))
      if range.length == 0 {
        if start > stop || start == end && end < string.length { continue }
      } else if start >= stop {
        continue
      }
      let a = CTLineGetOffsetForStringIndex(line, start, nil)
      let b = CTLineGetOffsetForStringIndex(line, stop, nil)
      boxes.append(
        CGRect(
          x: rect.maxX - CGFloat(index) * step - layout.pitch,
          y: origin(line) + min(a, b), width: layout.pitch, height: max(1, abs(b - a))))
    }
    return boxes
  }

  func fragments(_ range: NSRange, from label: UIView, to view: UIView) -> [UITextSelectionRect] {
    let boxes = rectangles(range)
    return boxes.enumerated().map { i, box in
      ColumnRect(label.convert(box, to: view), i == 0, i == boxes.count - 1)
    }
  }

  func caret(_ position: Int) -> CGRect {
    rectangles(NSRange(location: position, length: 0)).first ?? .zero
  }
}

// UIKit extends a horizontal word while a handle crosses a line. In columns
// the moving handle follows the nearest insertion point on the new line.
@MainActor
final class ColumnDrag: UILongPressGestureRecognizer, UIGestureRecognizerDelegate,
  @preconcurrency UIEditMenuInteractionDelegate
{
  private lazy var menu = UIEditMenuInteraction(delegate: self)
  private var anchor: UITextPosition?
  // Paragraph actions are valid only after the engine accepts this selection.
  private var waitingForReport: Int?

  init() {
    super.init(target: nil, action: nil)
    delegate = self
    minimumPressDuration = 0
    addTarget(self, action: #selector(move))
  }

  func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
    begin(at: touch.location(in: view))
  }

  func editMenuInteraction(
    _ interaction: UIEditMenuInteraction, targetRectFor configuration: UIEditMenuConfiguration
  ) -> CGRect {
    guard let input = view as? UITextInput, let range = input.selectedTextRange else {
      return .null
    }
    return input.selectionRects(for: range).reduce(CGRect.null) { $0.union($1.rect) }
  }

  func editMenuInteraction(
    _ interaction: UIEditMenuInteraction, menuFor configuration: UIEditMenuConfiguration,
    suggestedActions: [UIMenuElement]
  ) -> UIMenu? {
    guard let reader = view as? UITextView else { return nil }
    return reader.delegate?.textView?(
      reader, editMenuForTextIn: reader.selectedRange, suggestedActions: suggestedActions)
  }

  func detach() {
    waitingForReport = nil
    menu.view?.removeInteraction(menu)
    view?.removeGestureRecognizer(self)
  }

  func begin(at point: CGPoint) -> Bool {
    guard let input = view as? UITextInput, let range = input.selectedTextRange, !range.isEmpty
    else { return false }
    let boxes = input.selectionRects(for: range)
    guard let first = boxes.first, first.isVertical, let last = boxes.last else { return false }
    let start = hypot(point.x - first.rect.maxX, point.y - first.rect.minY)
    let end = hypot(point.x - last.rect.minX, point.y - last.rect.maxY)
    guard min(start, end) <= 22 else { return false }
    waitingForReport = nil
    anchor = start < end ? range.end : range.start
    return true
  }

  func gestureRecognizer(
    _ recognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer
  ) -> Bool {
    true
  }

  override func reset() {
    anchor = nil
    super.reset()
  }

  @objc private func move() {
    if state == .changed || state == .ended { extend(to: location(in: view)) }
    if state == .ended { finish() }
  }

  func extend(to point: CGPoint) {
    guard let input = view as? UITextInput, let anchor, let next = input.closestPosition(to: point)
    else { return }
    let order = input.compare(anchor, to: next)
    guard order != .orderedSame else { return }
    let ordered = order == .orderedAscending
    guard let span = input.textRange(from: ordered ? anchor : next, to: ordered ? next : anchor)
    else { return }
    if let current = input.selectedTextRange,
      input.compare(current.start, to: span.start) != .orderedSame
        || input.compare(current.end, to: span.end) != .orderedSame
    {
      let delegate = view is UITextView ? nil : input.inputDelegate
      delegate?.selectionWillChange(input)
      input.selectedTextRange = span
      delegate?.selectionDidChange(input)
      if #available(iOS 17, *) {
        view?.interactions.compactMap { $0 as? UITextSelectionDisplayInteraction }.first?
          .setNeedsSelectionUpdate()
      }
    }
  }

  func finish() {
    if let reader = view as? UITextView, let version = pendingParagraphMenu(reader) {
      waitingForReport = version
      return
    }
    present()
  }

  fileprivate func reported(_ version: Int) {
    guard waitingForReport == version else { return }
    waitingForReport = nil
    present()
  }

  private func present() {
    guard let view, view.isFirstResponder, let input = view as? UITextInput,
      let span = input.selectedTextRange
    else { return }
    if menu.view == nil { view.addInteraction(menu) }
    let rect = input.firstRect(for: span)
    menu.presentEditMenu(
      with: UIEditMenuConfiguration(
        identifier: nil, sourcePoint: CGPoint(x: rect.midX, y: rect.midY)))
  }
}

@MainActor func attachColumnDrag(_ view: UIView, _ owner: UIView) {
  if owner is UILabel { view.addGestureRecognizer(ColumnDrag()) }
}

@MainActor func columnFragments(_ label: UILabel, _ range: NSRange, _ input: UIView)
  -> [UITextSelectionRect]?
{
  columnSelection(label)?.fragments(range, from: label, to: input)
}

@inline(__always) private func pendingParagraphMenu(_: some UITextView) -> Int? { nil }

@MainActor func columnMenuReady(
  _ host: SessionView?, _ id: UInt32, _ observer: UITextViewDelegate, _ version: Int
) {
  guard let view = host?.views[id] as? UITextView, view.delegate === observer else { return }
  for case let drag as ColumnDrag in view.gestureRecognizers ?? [] {
    drag.reported(version)
  }
}
