func projectsSearchTokens(_ scene: Snapshot, _ id: UInt32) -> Bool {
  scene.node(id)?.kind == SceneKind.select.rawValue && scene.hasSearchTokens(id)
}

extension Snapshot {
  func tokenOwner(_ field: UInt32) -> UInt32? {
    guard let hints: ExactSceneFieldHints = row(field, .fieldhints), hints.search != 0,
      let parent = UInt32(exactly: parent(field))
    else { return nil }
    return children(parent).first(where: hasSearchTokens)
  }
}

// A change to an option updates its select even when the query did not change.
@MainActor func projectSearchTokens(_ host: SessionView, _ scene: Snapshot, _ id: UInt32) -> Bool {
  guard projectsSearchTokens(scene, id), let parent = UInt32(exactly: scene.parent(id)) else {
    return false
  }
  for sibling in scene.children(parent) {
    if let field = (host.views[sibling] ?? appSearchField(host, sibling)) as? MacTokenSearch {
      field.applyTokens(scene)
    }
  }
  return true
}

@MainActor func makeMacSearch(_ host: SessionView, _ node: ExactSceneNode, _ scene: Snapshot)
  -> MacHeaderSearch
{
  scene.tokenOwner(node.node) == nil ? MacHeaderSearch(host, node) : MacTokenSearch(host, node)
}

private final class MacTokenCell: MacHeaderSearchCell {
  override func accessibilityChildren() -> [Any]? {
    let controls = super.accessibilityChildren() ?? []
    guard let field = controlView as? MacTokenSearch else { return controls }
    return controls + (field.strip.accessibilityChildren() ?? [])
  }

  func room(_ bounds: NSRect) -> NSRect { super.searchTextRect(forBounds: bounds) }

  override func searchTextRect(forBounds bounds: NSRect) -> NSRect {
    let rect = room(bounds)
    guard let field = controlView as? MacTokenSearch else { return rect }
    return rect.divided(atDistance: field.tokenWidth(rect), from: .minXEdge).remainder
  }
}

final class MacTokenSearch: MacHeaderSearch, MacBorderSurface {
  override class var cellClass: AnyClass? {
    get { MacTokenCell.self }
    set {}
  }

  var edgeLayers: MacBorderLayers?
  private var binding: (UInt32, UInt32)?
  private var shown = [SearchFilter]()
  fileprivate let strip = NSScrollView()

  override var host: SessionView? {
    if let owner, owner.views[nodeId] === self { return owner }
    return super.host
  }

  fileprivate func tokenWidth(_ room: NSRect) -> CGFloat {
    min(strip.documentView?.frame.width ?? 0, max(0, room.width - 40))
  }

  override func layout() {
    super.layout()
    edgeLayers?.layout(self)
    guard let cell = cell as? MacTokenCell else { return }
    let room = cell.room(bounds)
    let width = tokenWidth(room)
    strip.frame = NSRect(x: room.minX, y: bounds.midY - 10, width: width, height: 20)
    if let clip = currentEditor()?.superview as? NSClipView, clip.superview === self {
      let rect = cell.searchTextRect(forBounds: bounds)
      if clip.frame != rect { clip.frame = rect }
    }
  }

  func applyTokens(_ scene: Snapshot) {
    guard let id = scene.tokenOwner(nodeId), let node = scene.node(id) else { return }
    let next = scene.searchFilters(id).filter(\.selected)
    let enabled = isEnabled && scene.acceptsTarget(id, generation: node.generation)
    if let binding, binding == (id, node.generation),
      shown.elementsEqual(next, by: { $0.key == $1.key && macSameUTF8($0.title, $1.title) }),
      let buttons = strip.documentView?.subviews as? [NSButton]
    {
      for button in buttons where button.isEnabled != enabled { button.isEnabled = enabled }
      return
    }
    binding = (id, node.generation)
    shown = next
    let row = NSView()
    var x: CGFloat = 0
    for (index, filter) in next.enumerated() {
      let button = NSButton(
        title: filter.title + " ×", target: self, action: #selector(removeToken))
      button.tag = index
      button.bezelStyle = .roundRect
      button.controlSize = .small
      button.refusesFirstResponder = true
      button.isEnabled = enabled
      button.cell?.setAccessibilityLabel("Remove " + filter.title)
      button.sizeToFit()
      button.frame.origin = NSPoint(x: x, y: (20 - button.frame.height) / 2)
      x = button.frame.maxX + 2
      row.addSubview(button)
    }
    row.frame.size = NSSize(width: x, height: 20)
    strip.drawsBackground = false
    strip.documentView = row
    if strip.superview == nil { addSubview(strip) }
    needsLayout = true
    needsDisplay = true
  }

  override func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector)
    -> Bool
  {
    if sel == #selector(NSResponder.deleteBackward(_:)), !textView.hasMarkedText(),
      textView.selectedRange() == NSRange(location: 0, length: 0), let last = shown.last,
      let binding
    {
      change(last.key, selected: false, binding: binding)
      return true
    }
    return super.control(control, textView: textView, doCommandBy: sel)
  }

  @objc private func removeToken(_ button: NSButton) {
    guard button.superview === strip.documentView, let binding, let window else { return }
    let key = shown[button.tag].key
    if currentEditor() == nil, !window.makeFirstResponder(self) { return }
    change(key, selected: false, binding: binding)
  }

  private func change(_ key: [UInt8], selected: Bool, binding: (UInt32, UInt32)) {
    guard let current = self.binding, current == binding, isEnabled, let host, let window,
      window === macInputWindow(host), let scene = host.snapshot,
      scene.acceptsTarget(nodeId, generation: generation),
      scene.tokenOwner(nodeId) == binding.0,
      scene.acceptsTarget(binding.0, generation: binding.1)
    else { return }
    let options = scene.searchFilters(binding.0)
    guard let option = options.first(where: { $0.key == key }), option.selected != selected else {
      return
    }
    let wire = options.filter { $0.key == key ? selected : $0.selected }.map { $0.value + "\0" }
      .joined()
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: binding.0, generation: binding.1)
    guard postAppText(host, target, wire, scene) else { return }
    (currentEditor() as? NSTextView)?.undoManager?.registerUndo(withTarget: self) { field in
      field.change(key, selected: !selected, binding: binding)
    }
    activateNativeModules(host)
    host.take()
  }
}
