import AppKit

// A flattened box still owns its place in the scene. An article, a scroller
// and a paragraph with its own reader each keep their selection independent.
extension Snapshot {
  fileprivate func selectionOwner(_ id: UInt32) -> UInt32? {
    var current = id
    while let node = node(current),
      node.flags & (SceneFlag.pressable | SceneFlag.editable | SceneFlag.scrolls) == 0,
      current == id || node.kind == SceneKind.box.rawValue
    {
      if let boundary: ExactSceneTextSelection = row(current, .textselection) {
        return current != id && boundary.enabled == 1 ? current : nil
      }
      guard let parent = UInt32(exactly: parent(current)) else { break }
      current = parent
    }
    return nil
  }
}

@MainActor func inheritedReader(
  _ host: SessionView, _ scene: Snapshot, _ id: UInt32, _ old: MacParagraph?, _ rect: NSRect
) -> MacParagraph? {
  guard let owner = scene.selectionOwner(id) else { return nil }
  let reader = old as? MacGroupReader ?? MacGroupReader(frame: rect)
  reader.sessionView = host
  reader.owner = owner
  return reader
}

@MainActor func refreshMacSelectionGroup(_ host: SessionView) {
  host.editorData.selectionGroup?.refresh(host)
}

@MainActor final class MacSelectionGroup {
  private struct Part {
    weak var reader: MacGroupReader?
    let id, generation: UInt32
    let text: String
    let start: Int
    var end: Int { start + text.utf16.count }
  }

  private let parts: [Part]
  private let owner: UInt32
  private var anchor = 0
  private(set) var span = NSRange()
  private(set) var projecting = false

  fileprivate init(_ reader: MacGroupReader, _ host: SessionView) {
    owner = reader.owner
    parts = Self.collect(host, owner)
  }

  private static func collect(_ host: SessionView, _ owner: UInt32) -> [Part] {
    guard let scene = host.snapshot else { return [] }
    var parts = [Part]()
    var stack = [owner]
    while let id = stack.popLast() {
      guard let node = scene.node(id), !scene.inert(id),
        node.flags
          & (SceneFlag.disabled | SceneFlag.pressable | SceneFlag.editable | SceneFlag.scrolls) == 0
      else { continue }
      let boundary: ExactSceneTextSelection? = scene.row(id, .textselection)
      if id != owner && boundary != nil { continue }
      if node.kind == SceneKind.box.rawValue {
        stack.append(contentsOf: scene.children(id).reversed())
      } else if let view = host.views[id] as? SceneTextView,
        let reader = MacParagraph.reader(view) as? MacGroupReader, reader.owner == owner,
        reader.isSelectable, reader.window != nil, !reader.isHiddenOrHasHiddenAncestor,
        !reader.bounds.isEmpty, !reader.string.isEmpty
      {
        parts.append(
          Part(
            reader: reader, id: id, generation: node.generation,
            text: reader.string, start: parts.last.map { $0.end + 2 } ?? 0))
      }
    }
    return parts
  }

  func refresh(_ host: SessionView) {
    let current = Self.collect(host, owner)
    if !parts.elementsEqual(
      current,
      by: {
        $0.reader === $1.reader && $0.id == $1.id && $0.generation == $1.generation
          && $0.text.utf8.elementsEqual($1.text.utf8)
      })
    {
      clear(host)
    }
  }

  func clear(_ host: SessionView) {
    host.editorData.selectionGroup = nil
    for part in parts { part.reader?.setSelectedRange(NSRange()) }
  }

  fileprivate func contains(_ reader: MacGroupReader) -> Bool {
    parts.contains { $0.reader === reader }
  }

  fileprivate func position(_ reader: MacGroupReader, _ event: NSEvent) -> Int? {
    guard let part = parts.first(where: { $0.reader === reader }) else { return nil }
    let point = reader.convert(event.locationInWindow, from: nil)
    let index = reader.characterIndexForInsertion(at: point)
    guard index != NSNotFound else { return nil }
    return part.start + min(part.text.utf16.count, index)
  }

  fileprivate func click(_ reader: MacGroupReader, _ event: NSEvent, extending: Bool) {
    guard let position = position(reader, event) else { return }
    if !extending { anchor = position }
    extend(to: position)
  }

  func drag(_ event: NSEvent) {
    var nearest = CGFloat.infinity
    var target: MacGroupReader?
    for part in parts {
      guard let reader = part.reader else { continue }
      let point = reader.convert(event.locationInWindow, from: nil)
      let rect = reader.bounds
      let distance = hypot(
        max(rect.minX - point.x, point.x - rect.maxX, 0),
        max(rect.minY - point.y, point.y - rect.maxY, 0))
      if distance < nearest {
        target = reader
        nearest = distance
        if distance == 0 { break }
      }
    }
    if let target { click(target, event, extending: true) }
  }

  func selectAll() {
    anchor = 0
    extend(to: parts.last?.end ?? 0)
  }

  private func extend(to position: Int) {
    projecting = true
    defer { projecting = false }
    span = NSRange(location: min(anchor, position), length: abs(anchor - position))
    for part in parts {
      guard let reader = part.reader else { continue }
      let start = min(part.end, max(part.start, span.location))
      let end = max(start, min(part.end, NSMaxRange(span)))
      let local = NSRange(location: start - part.start, length: end - start)
      if reader.selectedRange() != local { reader.setSelectedRange(local) }
    }
  }

  private func paragraphs() -> [(NSAttributedString, Int)] {
    parts.compactMap { part in
      part.reader?.textStorage.map { ($0 as NSAttributedString, part.start) }
    }
  }

  var types: [NSPasteboard.PasteboardType] { paragraphTypes(span, paragraphs) }

  func write(to board: NSPasteboard, type: NSPasteboard.PasteboardType) -> Bool {
    guard span.length > 0, types.contains(type) else { return false }
    let document = parts.map(\.text).joined(separator: "\n\n") as NSString
    let text = copiedText(document.substring(with: span), span, type, paragraphs)
    return board.setString(text, forType: type)
  }
}

// The inline presenter supplies the original words of each attachment.
@inline(__always) private func paragraphTypes<T>(_: NSRange, _: () -> [T])
  -> [NSPasteboard.PasteboardType]
{
  [.string, NSPasteboard.PasteboardType("NSStringPboardType")]
}
@inline(__always) private func copiedText<T>(
  _ text: String, _: NSRange, _: NSPasteboard.PasteboardType, _: () -> [T]
) -> String { text }

@MainActor private final class MacGroupReader: MacParagraph {
  weak var sessionView: SessionView?
  var owner: UInt32 = 0

  private var active: MacSelectionGroup? {
    guard let group = sessionView?.editorData.selectionGroup, group.contains(self) else {
      return nil
    }
    return group
  }

  private func begin() -> MacSelectionGroup? {
    guard let host = sessionView, window?.makeFirstResponder(self) == true else { return nil }
    host.editorData.selectionGroup?.clear(host)
    let group = MacSelectionGroup(self, host)
    host.editorData.selectionGroup = group
    return group
  }

  // A local keyboard selection or removeAllRanges replaces the group range.
  override func setSelectedRanges(
    _ ranges: [NSValue], affinity: NSSelectionAffinity, stillSelecting: Bool
  ) {
    if let host = sessionView, let group = host.editorData.selectionGroup, !group.projecting,
      selectedRanges != ranges, group.contains(self)
    {
      group.clear(host)
    }
    super.setSelectedRanges(ranges, affinity: affinity, stillSelecting: stillSelecting)
  }

  private func hitsLink(_ event: NSEvent) -> Bool {
    guard let window, let storage = textStorage else { return false }
    let point = window.convertPoint(toScreen: event.locationInWindow)
    let index = characterIndex(for: point)
    guard index < storage.length, storage.attribute(.link, at: index, effectiveRange: nil) != nil
    else { return false }
    // In the space after a wrapped line the nearest character can be on the next line.
    let range = NSRange(location: index, length: 1)
    return firstRect(forCharacterRange: range, actualRange: nil).contains(point)
  }

  override func mouseDown(with event: NSEvent) {
    if event.modifierFlags.contains(.control) { return super.mouseDown(with: event) }
    if event.clickCount > 1 || (!event.modifierFlags.contains(.shift) && hitsLink(event)) {
      if let host = sessionView { active?.clear(host) }
      window?.makeFirstResponder(self)
      return super.mouseDown(with: event)
    }
    if event.modifierFlags.contains(.shift), let active {
      active.click(self, event, extending: true)
    } else {
      begin()?.click(self, event, extending: false)
    }
  }

  override func mouseDragged(with event: NSEvent) {
    _ = autoscroll(with: event)
    active?.drag(event)
  }

  override func menu(for event: NSEvent) -> NSMenu? {
    // At a paragraph break the group can include the click even when the local range is empty.
    if let host = sessionView, let group = active, let index = group.position(self, event),
      !(group.span.location...NSMaxRange(group.span)).contains(index)
    {
      group.clear(host)
      window?.makeFirstResponder(self)
    }
    return super.menu(for: event)
  }

  override func selectAll(_ sender: Any?) {
    begin()?.selectAll()
  }

  override func resignFirstResponder() -> Bool {
    guard super.resignFirstResponder() else { return false }
    // AppKit moves focus before delivering a Shift-click to the other reader.
    if let group = active, let host = sessionView {
      DispatchQueue.main.async { [weak host, weak group, weak window] in
        guard let host, let group, host.editorData.selectionGroup === group else { return }
        if let next = window?.firstResponder as? MacGroupReader, group.contains(next) { return }
        group.clear(host)
      }
    }
    return true
  }

  override func validateMenuItem(_ item: NSMenuItem) -> Bool {
    // The drag can start just past the last character of the first responder.
    if item.action == #selector(copy(_:)), let active { return active.span.length > 0 }
    return super.validateMenuItem(item)
  }

  override func copy(_ sender: Any?) {
    guard let active else { return super.copy(sender) }
    _ = writeSelection(to: .general, types: active.types)
  }

  override var writablePasteboardTypes: [NSPasteboard.PasteboardType] {
    active?.types ?? super.writablePasteboardTypes
  }

  override func writeSelection(to board: NSPasteboard, type: NSPasteboard.PasteboardType) -> Bool {
    if let active { return active.write(to: board, type: type) }
    return super.writeSelection(to: board, type: type)
  }
}
