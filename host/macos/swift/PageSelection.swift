import AppKit

/// The text view that holds a session's selection of page text (LLP 1252.000 D2).
///
/// It has the words of every paragraph that the selection covers or can reach on the screen. So
/// AppKit answers for Copy, the menu, Services and the keys, as it does for any text. The
/// paragraphs draw their own words and what is selected of them, and this view shows nothing.
@MainActor final class MacPageReader: NSTextView {
  private struct Part {
    weak var view: SceneTextView?
    var id: UInt32 = 0
    var generation: UInt32 = 0
    let text: String
    var range: NSRange
    var end: Int { NSMaxRange(range) }

    /// What a range of the page takes of this paragraph, in its own characters.
    func shares(_ selected: NSRange) -> NSRange {
      let shared = NSIntersectionRange(selected, range)
      return shared.length > 0
        ? NSRange(location: shared.location - range.location, length: shared.length) : NSRange()
    }
  }

  private struct Paragraph {
    let view: SceneTextView
    let id, generation: UInt32
  }

  static let gap = "\n\n"
  private weak var host: SessionView?
  private var owner: UInt32 = 0
  /// Whether the owner scrolls, so that a scroller in it does not end the group.
  private var scrolls = false
  /// Whether the engine answers for the rows of the owner. Any other group is one row.
  private var isList = false
  /// The rows whose words this view has, and the parts of each.
  private var rows = 0..<0
  private var parts: [[Part]] = []
  /// The places of the parts that a mounted paragraph shows.
  private var live: [(row: Int, part: Int)] = []
  private var anchor = NSRange()
  private var showing = false

  static func of(_ host: SessionView) -> MacPageReader {
    if let reader = host.editorData.pageReader { return reader }
    let reader = MacPageReader(frame: .zero)
    reader.host = host
    reader.isRichText = false
    reader.drawsBackground = false
    reader.enabledTextCheckingTypes = 0
    reader.isVerticallyResizable = false
    reader.textContainer?.lineFragmentPadding = 0
    reader.textContainer?.widthTracksTextView = false
    // The words of a whole document are laid out only where a key or a menu asks for them.
    reader.layoutManager?.backgroundLayoutEnabled = false
    reader.layoutManager?.allowsNonContiguousLayout = true
    reader.alphaValue = 0
    host.editorData.pageReader = reader
    return reader
  }

  // Switching off editing after creation can start text input services on the main thread.
  override var isEditable: Bool {
    get { false }
    set {}
  }
  override var inputContext: NSTextInputContext? { nil }
  override func hitTest(_: NSPoint) -> NSView? { nil }
  override func draw(_: NSRect) {}
  override var canBecomeKeyView: Bool { false }
  // The paragraphs are in the tree. This is only where the focus is.
  override func isAccessibilityElement() -> Bool {
    window?.firstResponder === self && selectedRange().length > 0
  }

  // MARK: The paragraphs

  private var shown: [Part] { live.map { parts[$0.row - rows.lowerBound][$0.part] } }

  private func part(of view: SceneTextView) -> Part? { shown.first { $0.view === view } }

  /// Takes the words of the paragraphs that a selection from `view` can reach.
  private func take(_ view: SceneTextView) {
    guard let host, let scene = host.snapshot else { return }
    show(NSRange())
    let id = view.selectionNode
    owner = selectionOwner(scene, id) ?? id
    scrolls = scene.node(owner).map { $0.flags & SceneFlag.scrolls != 0 } == true
    isList = scrolls && scene.children(owner).contains { rowPlace(host, $0) != nil }
    let mounted = collect(host, scene)
    let start = mounted.first { $0.value.contains { $0.view === view } }?.key ?? 0
    (rows, parts, live) = (start..<start, [], [])
    edit { textStorage?.setAttributedString(NSAttributedString()) }
    if isList { holdRows(host, owner) }
    reach(mounted)
    let content = view.label?.contentRect(view.bounds).width ?? view.bounds.width
    textContainer?.size = CGSize(width: max(1, content), height: .greatestFiniteMagnitude)
    if superview !== host { host.addSubview(self) }
    nextResponder = view.enclosingScrollView ?? host
    place()
  }

  /// The mounted paragraphs of the group, by row.
  private func collect(_ host: SessionView, _ scene: Snapshot) -> [Int: [Paragraph]] {
    guard isList else { return [0: paragraphs(host, scene, owner)] }
    var found: [Int: [Paragraph]] = [:]
    for child in scene.children(owner) {
      if let row = rowPlace(host, child) { found[row] = paragraphs(host, scene, child) }
    }
    return found
  }

  private func paragraphs(_ host: SessionView, _ scene: Snapshot, _ root: UInt32) -> [Paragraph] {
    var found: [Paragraph] = []
    var stack = [root]
    var stops = SceneFlag.disabled | SceneFlag.pressable | SceneFlag.editable
    if !scrolls { stops |= SceneFlag.scrolls }
    while let id = stack.popLast() {
      guard let node = scene.node(id), !scene.inert(id) else { continue }
      if let view = host.views[id] as? SceneTextView {
        if view.joinsSelection, id == owner || selectionOwner(scene, id) == owner,
          view.window != nil, !view.isHiddenOrHasHiddenAncestor, !view.selectionWords.isEmpty
        {
          found.append(Paragraph(view: view, id: id, generation: node.generation))
        }
      } else if node.kind == SceneKind.box.rawValue || node.flags & SceneFlag.scrolls != 0 {
        let boundary: ExactSceneTextSelection? = scene.row(id, .textselection)
        if node.flags & stops == 0, id == owner || boundary == nil {
          stack.append(contentsOf: scene.children(id).reversed())
        }
      }
    }
    return found
  }

  /// Connects the parts with the mounted paragraphs. False if the words of one are others now.
  private func bind(_ mounted: [Int: [Paragraph]]) -> Bool {
    var next: [(row: Int, part: Int, paragraph: Paragraph)] = []
    for (row, found) in mounted where rows.contains(row) {
      let old = parts[row - rows.lowerBound]
      if isList, found.isEmpty { continue }
      guard found.count == old.count else { return false }
      for (i, (part, paragraph)) in zip(old, found).enumerated() {
        // A row that comes back has other nodes, so its words decide.
        let same = part.id == paragraph.id && part.generation == paragraph.generation
        guard same || isList || part.id == 0,
          macSameUTF8(part.text, paragraph.view.selectionWords)
        else { return false }
        next.append((row, i, paragraph))
      }
    }
    // The paragraphs from before stay until here, so that `clear` can still reach them.
    for at in live { parts[at.row - rows.lowerBound][at.part].view = nil }
    for (row, i, paragraph) in next {
      let at = row - rows.lowerBound
      parts[at][i].view = paragraph.view
      (parts[at][i].id, parts[at][i].generation) = (paragraph.id, paragraph.generation)
    }
    live = next.map { ($0.row, $0.part) }.sorted { ($0.0, $0.1) < ($1.0, $1.1) }
    return true
  }

  /// Takes the words of the mounted rows that follow on from the ones this view has.
  private func reach(_ mounted: [Int: [Paragraph]]) {
    var (low, high) = (rows.lowerBound, rows.upperBound)
    while mounted[low - 1] != nil { low -= 1 }
    while mounted[high] != nil { high += 1 }
    if low..<high != rows { grow(to: low..<high, mounted) }
  }

  /// Takes the words of more rows, on either side of the ones this view has.
  @discardableResult private func grow(to wanted: Range<Int>, _ mounted: [Int: [Paragraph]]) -> Bool
  {
    let low = min(wanted.lowerBound, rows.lowerBound)
    let high = max(wanted.upperBound, rows.upperBound)
    guard let host, let above = words(host, low..<rows.lowerBound, mounted),
      let below = words(host, rows.upperBound..<high, mounted)
    else { return false }

    func add(_ words: [[NSAttributedString]], to text: NSMutableAttributedString, _ end: Int?)
      -> [[Part]]
    {
      var end = end
      return words.map { row in
        row.map { word in
          if end != nil { text.append(NSAttributedString(string: Self.gap)) }
          let start = end.map { $0 + Self.gap.utf16.count } ?? 0
          text.append(word)
          end = start + word.length
          return Part(text: word.string, range: NSRange(location: start, length: word.length))
        }
      }
    }
    let end = parts.last { !$0.isEmpty }?.last?.end
    let (head, tail) = (NSMutableAttributedString(), NSMutableAttributedString())
    let first = add(above, to: head, nil)
    let last = add(below, to: tail, end)
    if head.length > 0, end != nil || tail.length > 0 {
      head.append(NSAttributedString(string: Self.gap))
    }
    let shift = head.length
    var others = parts + last
    if shift > 0 {
      for row in others.indices {
        for i in others[row].indices { others[row][i].range.location += shift }
      }
    }
    var selected = selectedRange()
    selected.location += shift
    anchor.location += shift
    parts = first + others
    rows = low..<high
    edit {
      textStorage?.append(tail)
      textStorage?.insert(head, at: 0)
      setSelectedRange(selected)
    }
    return bind(mounted)
  }

  /// The words of some rows. The engine gives those of a row that is not mounted.
  private func words(_ host: SessionView, _ range: Range<Int>, _ mounted: [Int: [Paragraph]])
    -> [[NSAttributedString]]?
  {
    var found: [[NSAttributedString]] = []
    var row = range.lowerBound
    while row < range.upperBound {
      if let paragraphs = mounted[row] {
        found.append(paragraphs.map(\.view.styledSelectionWords))
        row += 1
        continue
      }
      var end = row + 1
      while end < range.upperBound, mounted[end] == nil { end += 1 }
      guard let words = rowWords(host, owner, row..<end) else { return nil }
      found += words.map { $0.map { NSAttributedString(string: $0) } }
      row = end
    }
    return found
  }

  /// Changes the words or the selection of this view, and leaves the paragraphs as they are.
  private func edit(_ change: () -> Void) {
    let was = showing
    showing = true
    change()
    showing = was
  }

  /// Follows a new revision, and ends the selection if the words that it is in are others now.
  func refresh() {
    guard !parts.isEmpty, let host, let scene = host.snapshot else { return }
    let mounted = collect(host, scene)
    guard !isList || holdsRows(host), bind(mounted) else { return clear() }
    if isList { reach(mounted) }
    show(selectedRange())
    place()
  }

  func clear() {
    show(NSRange())
    let focused = window?.firstResponder === self
    if focused { window?.makeFirstResponder(nil) }
    if isList, let host { holdRows(host, 0) }
    (rows, parts, live, isList) = (0..<0, [], [], false)
    super.setSelectedRanges(
      [NSValue(range: NSRange())], affinity: .downstream, stillSelecting: false)
    textStorage?.setAttributedString(NSAttributedString())
    removeFromSuperview()
    if focused { host?.restoreRootResponder() }
  }

  /// Shows what is selected in each paragraph.
  private func show(_ range: NSRange) {
    showing = true
    defer { showing = false }
    let active = window?.firstResponder === self && window?.isKeyWindow == true
    for part in shown { part.view?.selectWords(part.shares(range), active: active) }
  }

  override func setSelectedRanges(
    _ ranges: [NSValue], affinity: NSSelectionAffinity, stillSelecting: Bool
  ) {
    super.setSelectedRanges(ranges, affinity: affinity, stillSelecting: stillSelecting)
    guard !showing else { return }
    show(selectedRange())
    if !stillSelecting { place() }
  }

  override func becomeFirstResponder() -> Bool {
    defer { DispatchQueue.main.async { [weak self] in self.map { $0.show($0.selectedRange()) } } }
    return super.becomeFirstResponder()
  }

  override func resignFirstResponder() -> Bool {
    defer { DispatchQueue.main.async { [weak self] in self.map { $0.show($0.selectedRange()) } } }
    return super.resignFirstResponder()
  }

  // MARK: Places

  /// Puts this view where the selection shows, for what asks where the focus is.
  private func place() {
    guard let host, superview === host else { return }
    let shown = self.shown
    let visible = shown.reduce(CGRect.null) { all, part in
      guard let view = part.view, part.shares(selectedRange()).length > 0 else { return all }
      return all.union(host.convert(view.visibleRect, from: view))
    }
    let next =
      visible.isNull ? shown.first?.view.map { host.convert($0.bounds, from: $0) } : visible
    if let next, frame != next { frame = next }
  }

  override func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?)
    -> NSRect
  {
    for part in shown {
      let shared = part.shares(range)
      guard shared.length > 0, let view = part.view, let window = view.window,
        let box = view.selectionBox(of: shared)
      else { continue }
      actualRange?.pointee = NSRange(
        location: part.range.location + shared.location, length: shared.length)
      return window.convertToScreen(view.convert(box, to: nil))
    }
    return super.firstRect(forCharacterRange: range, actualRange: actualRange)
  }

  /// The place in the words that is nearest to a point of the window.
  private func position(_ point: NSPoint) -> Int? {
    var nearest: (distance: CGFloat, part: Part, view: SceneTextView)?
    for part in shown {
      guard let view = part.view, view.window != nil else { continue }
      let at = view.convert(point, from: nil)
      let distance = hypot(
        max(view.bounds.minX - at.x, at.x - view.bounds.maxX, 0),
        max(view.bounds.minY - at.y, at.y - view.bounds.maxY, 0))
      if nearest.map({ distance < $0.distance }) ?? true { nearest = (distance, part, view) }
      if distance == 0 { break }
    }
    guard let (_, part, view) = nearest else { return nil }
    return part.range.location + view.selectionIndex(at: view.convert(point, from: nil))
  }

  // MARK: The pointer

  func press(_ view: SceneTextView, _ event: NSEvent) {
    guard let window = view.window else { return }
    let extends =
      event.modifierFlags.contains(.shift) && window.firstResponder === self && include(view)
    if !extends { take(view) }
    guard let at = position(event.locationInWindow) else { return }
    window.makeFirstResponder(self)
    let unit: NSSelectionGranularity =
      event.clickCount > 2
      ? .selectByParagraph : event.clickCount == 2 ? .selectByWord : .selectByCharacter
    if !extends { anchor = self.unit(at, unit) }
    extend(to: at, unit)
    track(view.enclosingScrollView?.documentView, event, unit, window)
  }

  /// The word or the paragraph at a place. It leaves out the empty line between two paragraphs.
  private func unit(_ index: Int, _ unit: NSSelectionGranularity) -> NSRange {
    let found = selectionRange(
      forProposedRange: NSRange(location: index, length: 0), granularity: unit)
    guard let part = shown.first(where: { ($0.range.location...$0.end).contains(index) }) else {
      return found
    }
    let start = min(max(found.location, part.range.location), part.end)
    return NSRange(location: start, length: max(0, min(NSMaxRange(found), part.end) - start))
  }

  private func extend(to index: Int, _ unit: NSSelectionGranularity, tracking: Bool = true) {
    let there = self.unit(index, unit)
    setSelectedRanges(
      [NSValue(range: NSUnionRange(anchor, there))],
      affinity: there.location < anchor.location ? .upstream : .downstream,
      stillSelecting: tracking)
  }

  /// Follows the pointer until its button is up. A row that a list takes away in the meantime ends
  /// nothing, because no event goes to it.
  private func track(
    _ page: NSView?, _ first: NSEvent, _ unit: NSSelectionGranularity, _ window: NSWindow
  ) {
    var last = first
    var quiet = 0
    // Without a button down, no release will come for this press.
    while quiet < 8 {
      let next = window.nextEvent(
        matching: [.leftMouseDragged, .leftMouseUp], until: Date(timeIntervalSinceNow: 0.03),
        inMode: .eventTracking, dequeue: true)
      if let next, next.type == .leftMouseUp { break }
      if let next { last = next }
      quiet = next == nil && NSEvent.pressedMouseButtons & 1 == 0 ? quiet + 1 : 0
      let scrolled = last !== first && page?.autoscroll(with: last) == true
      guard next != nil || scrolled, last !== first, let at = position(last.locationInWindow)
      else { continue }
      extend(to: at, unit)
    }
    if let at = position(last.locationInWindow) { extend(to: at, unit, tracking: false) }
  }

  func select(_ range: NSRange, in view: SceneTextView) {
    if part(of: view) == nil { take(view) }
    guard let part = part(of: view) else { return }
    view.window?.makeFirstResponder(self)
    setSelectedRange(NSRange(location: part.range.location + range.location, length: range.length))
  }

  func selectAll(from view: SceneTextView) {
    take(view)
    view.window?.makeFirstResponder(self)
    selectAll(nil)
  }

  override func selectAll(_ sender: Any?) {
    if takeAll() { super.selectAll(sender) }
  }

  override func moveToEndOfDocumentAndModifySelection(_ sender: Any?) {
    if takeAll() { super.moveToEndOfDocumentAndModifySelection(sender) }
  }

  override func moveToBeginningOfDocumentAndModifySelection(_ sender: Any?) {
    if takeAll() { super.moveToBeginningOfDocumentAndModifySelection(sender) }
  }

  /// Takes every row. It beeps if one cannot be read, because Copy would leave words out.
  private func takeAll() -> Bool {
    guard isList, let host, let scene = host.snapshot else { return true }
    let whole = grow(to: 0..<rowCount(host, owner), collect(host, scene))
    if !whole { NSSound.beep() }
    return whole
  }

  /// Whether the selection can go to a paragraph. The rows on the way to it join this view.
  private func include(_ view: SceneTextView) -> Bool {
    if part(of: view) != nil { return true }
    guard isList, let host, let scene = host.snapshot,
      selectionOwner(scene, view.selectionNode) == owner
    else { return false }
    let mounted = collect(host, scene)
    guard let row = mounted.first(where: { $0.value.contains { $0.view === view } })?.key else {
      return false
    }
    return grow(to: row..<row + 1, mounted) && part(of: view) != nil
  }

  // MARK: The paragraphs with a text view of their own

  /// Ends the selection of the page where one of these selects by itself.
  func yield(_ reader: NSView) {
    guard !showing, shown.contains(where: { $0.view === reader.superview }) else { return }
    clear()
  }

  func covers(_ event: NSEvent, in view: SceneTextView) -> Bool {
    let selected = selectedRange()
    guard selected.length > 0, part(of: view) != nil,
      let at = position(event.locationInWindow)
    else { return false }
    return (selected.location...NSMaxRange(selected)).contains(at)
  }

  /// Opens a menu of AppKit's over the selection, which AppKit would replace by a word.
  func keep(_ menu: () -> NSMenu?) -> NSMenu? {
    let selected = selectedRange()
    showing = true
    let found = menu()
    showing = false
    window?.makeFirstResponder(self)
    setSelectedRange(selected)
    return found
  }

  // MARK: The menu

  /// The word at an event, unless what is selected already covers it.
  private func pick(_ event: NSEvent, in view: SceneTextView) {
    if part(of: view) == nil { take(view) }
    guard let at = position(event.locationInWindow) else { return }
    view.window?.makeFirstResponder(self)
    if !NSLocationInRange(at, selectedRange()) {
      setSelectedRange(
        selectionRange(
          forProposedRange: NSRange(location: at, length: 0), granularity: .selectByWord))
    }
  }

  func menu(for event: NSEvent, in view: SceneTextView) -> NSMenu? {
    pick(event, in: view)
    // AppKit looks for the clicked word in its own layout, so the click is given there.
    let selected = selectedRange()
    var own = super.firstRect(forCharacterRange: selected, actualRange: nil)
    own.size.width = min(own.width, 2)
    guard let window,
      let there = NSEvent.mouseEvent(
        with: event.type,
        location: window.convertPoint(fromScreen: NSPoint(x: own.midX, y: own.midY)),
        modifierFlags: event.modifierFlags, timestamp: event.timestamp,
        windowNumber: event.windowNumber, context: nil, eventNumber: event.eventNumber,
        clickCount: event.clickCount, pressure: event.pressure)
    else { return nil }
    let menu = super.menu(for: there)
    if selectedRange() != selected { setSelectedRange(selected) }
    return menu
  }

  func lookUp(_ event: NSEvent, in view: SceneTextView) {
    pick(event, in: view)
    let selected = selectedRange()
    guard let part = shown.first(where: { $0.shares(selected).length > 0 }), let view = part.view,
      let line = view.paintedLines.first, let box = view.selectionBox(of: part.shares(selected))
    else { return }
    let baseline = macLineMetrics(line.line, view.label?.lineHeight).baseline
    view.showDefinition(
      for: view.styledSelectionWords.attributedSubstring(from: part.shares(selected)),
      at: NSPoint(x: box.minX, y: box.minY + baseline))
  }

  override func writeSelection(to board: NSPasteboard, types: [NSPasteboard.PasteboardType]) -> Bool
  {
    guard selectedRange().length > 0 else { return false }
    if pageCopiesPills(self) { return super.writeSelection(to: board, types: types) }
    board.clearContents()
    return board.setString((string as NSString).substring(with: selectedRange()), forType: .string)
  }
}

@MainActor func refreshMacPageSelection(_ host: SessionView) {
  host.editorData.pageReader?.refresh()
}

@inline(__always) private func pageCopiesPills<T>(_: T) -> Bool { false }

/// The box that joins the paragraphs in it into one selection. A plan without one links the generic
/// overload.
@inline(__always) private func selectionOwner<T>(_: T, _: UInt32) -> UInt32? { nil }

// Only `user-select="text"` on a virtualized list links the concrete overloads.
@inline(__always) private func rowPlace<T>(_: T, _: UInt32) -> Int? { nil }
@inline(__always) private func rowCount<T>(_: T, _: UInt32) -> Int { 0 }
@inline(__always) private func rowWords<T>(_: T, _: UInt32, _: Range<Int>) -> [[String]]? { nil }
@inline(__always) private func holdRows<T>(_: T, _: UInt32) {}
@inline(__always) private func holdsRows<T>(_: T) -> Bool { false }
