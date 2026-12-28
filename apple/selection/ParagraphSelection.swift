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
    previous.textViewDidChangeSelection(view)
    return
  }
  let observer = ParagraphSelection(host, id, node.generation)
  objc_setAssociatedObject(view, key, observer, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  view.delegate = observer
}

@MainActor final class ParagraphSelection: NSObject, UITextViewDelegate {
  weak var host: SessionView?
  let id: UInt32
  let generation: UInt32
  private(set) var reported = NSRange()
  private(set) var selectionVersion = 0
  private var pending = NSRange()

  init(_ host: SessionView, _ id: UInt32, _ generation: UInt32) {
    self.host = host
    self.id = id
    self.generation = generation
  }

  func textViewDidChangeSelection(_ view: UITextView) {
    let range = view.selectedRange.length == 0 ? NSRange() : view.selectedRange
    guard pending != range else { return }
    pending = range
    selectionVersion += 1
    guard range != reported else { return }
    // TextKit can move the selection while a scene replaces its storage.
    DispatchQueue.main.async { [weak self, weak view, selectionVersion] in
      guard let self, self.selectionVersion == selectionVersion, let view, view.delegate === self,
        let host, host.views[id] === view,
        let scene = host.snapshot, scene.node(id)?.generation == generation,
        let target = scene.nativeTarget(id), !scene.inert(id),
        view.textStorage.string.utf8.elementsEqual(scene.text(id).utf8),
        let record = self.record(view, host, range)
      else { return }
      self.reported = range
      host.nativeInput(
        target, .selectionchange, request: nextSelectionReport(host, 0), value: record)
    }
  }

  private func record(_ view: UITextView, _ host: SessionView, _ range: NSRange) -> String? {
    guard reported != range else { return nil }
    if range.length == 0 { return view.selectedRange.length == 0 ? "0 0 none change\n" : nil }
    guard range == view.selectedRange, let selection = view.selectedTextRange,
      let text = view.text(in: selection), text.utf16.count == range.length
    else { return nil }
    var record = "\(range.location) \(NSMaxRange(range)) none change"
    for fragment in view.selectionRects(for: selection).prefix(256) {
      let r = view.convert(fragment.rect, to: host)
      if r.height > 0 && r.width > 0 {
        record += " \(r.minX) \(r.minY) \(r.width) \(r.height)"
      }
    }
    return record + "\n" + text
  }
}
