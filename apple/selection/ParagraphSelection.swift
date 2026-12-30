import UIKit

// Fields and paragraphs share the engine's sequence of selection reports.
@MainActor private final class SelectionSequence {
  var number: UInt64 = 0
}

@MainActor func nextSelectionReport(_ host: SessionView, _: UInt64) -> UInt64 {
  let key = unsafeBitCast(SelectionSequence.self, to: UnsafeRawPointer.self)
  let sequence: SelectionSequence
  if let existing = objc_getAssociatedObject(host, key) as? SelectionSequence {
    sequence = existing
  } else {
    sequence = SelectionSequence()
    objc_setAssociatedObject(host, key, sequence, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  sequence.number += 1
  return sequence.number
}

@MainActor func observeParagraph(_ view: SelectableParagraph, _ host: SessionView?, _ id: UInt32) {
  let key = unsafeBitCast(ParagraphSelection.self, to: UnsafeRawPointer.self)
  let previous = view.delegate as? ParagraphSelection
  guard let host, let scene = host.snapshot, let node = scene.node(id),
    let text: ExactSceneText = scene.row(id, .text), text.selectable == 3
  else {
    view.delegate = nil
    objc_setAssociatedObject(view, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return
  }
  if let previous, previous.id == id, previous.generation == node.generation {
    previous.display(view, scene.text(id))
    return
  }
  let observer = ParagraphSelection(host, id, node.generation)
  objc_setAssociatedObject(view, key, observer, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  view.delegate = observer
  observer.display(view, scene.text(id))
}

@MainActor final class ParagraphSelection: NSObject, UITextViewDelegate {
  weak var host: SessionView?
  let id: UInt32
  let generation: UInt32
  private var source = ""
  private var shown = ""
  private var reported: NSRange? = NSRange()
  private(set) var selectionVersion = 0
  private var pending: NSRange?

  init(_ host: SessionView, _ id: UInt32, _ generation: UInt32) {
    self.host = host
    self.id = id
    self.generation = generation
  }

  func display(_ view: UITextView, _ text: String) {
    let display = view.textStorage.string
    if !text.utf8.elementsEqual(source.utf8) || !display.utf8.elementsEqual(shown.utf8) {
      source = text
      shown = display
      selectionVersion += 1
      pending = nil
      if view.selectedRange.length > 0 { view.selectedRange = NSRange() }
    }
    textViewDidChangeSelection(view)
  }

  func matches(_ view: UITextView, _ scene: Snapshot) -> Bool {
    scene.inCommandPresentation(host, id) && source.utf8.elementsEqual(scene.text(id).utf8)
      && shown.utf8.elementsEqual(view.textStorage.string.utf8)
  }

  func delivered(_ range: NSRange) -> Bool { pending == nil && reported == range }

  func textViewDidChangeSelection(_ view: UITextView) {
    let range = view.selectedRange.length == 0 ? NSRange() : view.selectedRange
    guard pending != range, !delivered(range) else { return }
    selectionVersion += 1
    pending = range
    // TextKit can move the selection while a scene replaces its storage.
    DispatchQueue.main.async { [weak self, weak view, selectionVersion] in
      guard let self, self.selectionVersion == selectionVersion else { return }
      guard let view, view.delegate === self, let host, host.views[id] === view,
        let scene = host.snapshot, scene.node(id)?.generation == generation,
        let target = scene.nativeTarget(id), !scene.inert(id), matches(view, scene),
        let record = self.record(view, host, range)
      else {
        pending = nil
        return
      }
      let request = nextSelectionReport(host, 0)
      guard host.postNativeInput(target, .selectionchange, request: request, value: record) else {
        pending = nil
        return
      }
      // A queued report can lose its revision before the engine runs it.
      reported = nil
      host.runPosted(shown: true) { [weak self, weak host] _ in
        guard let self, self.selectionVersion == selectionVersion else { return }
        pending = nil
        var answer = ExactSceneNativeDecision()
        guard let session = host?.session, exact_session_native_decision(session, &answer),
          answer.request == request, answer.node == id, answer.generation == generation
        else { return }
        reported = range
        columnMenuReady(host, id, self, selectionVersion)
      }
    }
  }

  private func record(_ view: UITextView, _ host: SessionView, _ range: NSRange) -> String? {
    if range.length == 0 { return view.selectedRange.length == 0 ? "0 0 none change\n" : nil }
    guard range == view.selectedRange, let selection = view.selectedTextRange,
      let own = paragraphSourceRange(
        range, source, shown, host.textStyle(id)?.whitespace ?? 0,
        labelAt: { paragraphLabel(view.textStorage, $0) })
    else { return nil }
    var record = "\(own.location) \(NSMaxRange(own)) none change"
    let rectangles = view.selectionRects(for: selection).lazy.map {
      view.convert($0.rect, to: host)
    }
    for r in rectangles.filter({
      $0.minX.isFinite && $0.minY.isFinite && $0.width.isFinite && $0.height.isFinite
        && $0.width > 0 && $0.height > 0
    }).prefix(256) {
      record += " \(r.minX) \(r.minY) \(r.width) \(r.height)"
    }
    return record + "\n" + (source as NSString).substring(with: own)
  }
}

@inline(__always) private func paragraphLabel<T>(_: T, _: Int) -> String? { nil }

@inline(__always) private func columnMenuReady(
  _: SessionView?, _: UInt32, _: some UITextViewDelegate, _: Int
) {}
