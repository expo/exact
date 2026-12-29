import AppKit

extension MacToolbarHost.ItemSpec {
  var isCommand: Bool { identifier.hasPrefix("exact.command.") }
}

func macCommandDefaults(_ owner: MacToolbarHost) -> [NSToolbarItem.Identifier]? {
  guard owner.toolbar.allowsUserCustomization else { return nil }
  return owner.items.filter(\.isCommand).map { NSToolbarItem.Identifier($0.identifier) }
}

@MainActor func macCommandItem(_ owner: MacToolbarHost, _ spec: MacToolbarHost.ItemSpec)
  -> NSToolbarItem?
{
  guard spec.isCommand else { return nil }
  let item = NSToolbarItem(itemIdentifier: NSToolbarItem.Identifier(spec.identifier))
  updateCommand(item, owner, spec)
  return item
}

private func updateCommand(
  _ item: NSToolbarItem, _ owner: MacToolbarHost, _ spec: MacToolbarHost.ItemSpec
) {
  item.label = spec.title
  item.paletteLabel = spec.title
  item.toolTip = spec.toolTip ?? spec.title
  item.image = spec.symbolName.flatMap {
    macTemplateIcon($0, 17) ?? NSImage(systemSymbolName: $0, accessibilityDescription: spec.title)
  }
  item.tag = Int(spec.nodeId)
  item.target = owner
  item.action = #selector(owner.handleItem(_:))
  item.autovalidates = false
  item.isEnabled = spec.enabled
  MainActor.assumeIsolated { macApplyPriority(item, spec.flags) }
}

// Register the delegate only once the whole command set is available for restoration.
func macReconcileCommands(_ owner: MacToolbarHost, _ previous: [MacToolbarHost.ItemSpec]) -> Bool {
  let bar = owner.toolbar
  let commands = owner.items.filter(\.isCommand)
  guard !commands.isEmpty else { return false }
  if bar.delegate == nil {
    bar.allowsUserCustomization = true
    bar.delegate = owner
    bar.autosavesConfiguration = true
  }
  (bar as? MacPageToolbar)?.refreshPage(owner, previous: previous)
  for item in bar.items {
    if let spec = commands.first(where: { $0.identifier == item.itemIdentifier.rawValue }) {
      updateCommand(item, owner, spec)
    }
  }
  return true
}

// AppKit mirrors insertions and removals by index across toolbars with one identifier.
// Keep that toolbar for the saved commands. A window with page controls presents its
// own toolbar so adding Back here cannot remove a command in another window.
private final class MacPageToolbar: NSToolbar {
  let saved: NSToolbar
  private var applying = false
  private var pending = false
  private var observations: [NSKeyValueObservation] = []

  init(_ owner: MacToolbarHost) {
    saved = owner.toolbar
    super.init(identifier: UUID().uuidString)
    allowsUserCustomization = true
    delegate = owner
    displayMode = saved.displayMode
  }

  func connect() {
    for bar in [saved, self] {
      observations.append(
        bar.observe(\.displayMode) { [weak self] source, _ in
          guard let self else { return }
          let destination = source === self ? self.saved : self
          if destination.displayMode != source.displayMode {
            destination.displayMode = source.displayMode
          }
        })
      for name in [NSToolbar.willAddItemNotification, NSToolbar.didRemoveItemNotification] {
        NotificationCenter.default.addObserver(
          self, selector: #selector(changed(_:)), name: name, object: bar)
      }
    }
  }

  @objc private func changed(_ note: Notification) {
    guard !applying, !pending, let from = note.object as? NSToolbar else { return }
    pending = true
    // willAdd precedes insertion. Read the completed drag, including both halves of a move.
    DispatchQueue.main.async { [weak self] in
      guard let self, let owner = self.delegate as? MacToolbarHost else { return }
      self.pending = false
      self.apply(from, owner)
      if from === self { self.apply(self.saved, owner) }
    }
  }

  func refreshPage(_ owner: MacToolbarHost, previous: [MacToolbarHost.ItemSpec]) {
    applying = true
    defer { applying = false }
    for spec in owner.items where !spec.isCommand && !previous.contains(spec) {
      if let index = items.firstIndex(where: { $0.itemIdentifier.rawValue == spec.identifier }) {
        removeItem(at: index)
      }
    }
  }

  func apply(_ source: NSToolbar, _ owner: MacToolbarHost) {
    guard !applying, !pending else { return }
    applying = true
    defer { applying = false }
    let target = source === self ? saved : self
    let commands = source.items.map(\.itemIdentifier).filter {
      $0.rawValue.hasPrefix("exact.command.")
    }
    var ids = commands
    if target === self {
      let start = macSidebarItems(owner) ?? []
      let back = owner.showBackButton ? [MacToolbarHost.backId] : []
      let page = owner.identifiers.filter { !$0.rawValue.hasPrefix("exact.command.") }
      ids = start + back + commands + page
    }
    for (index, item) in target.items.enumerated().reversed()
    where !ids.contains(item.itemIdentifier) {
      target.removeItem(at: index)
    }
    for (index, id) in ids.enumerated() {
      if let old = target.items.firstIndex(where: { $0.itemIdentifier == id }) {
        if old == index { continue }
        target.removeItem(at: old)
      }
      target.insertItem(withItemIdentifier: id, at: index)
    }
    if target === self { centeredItemIdentifiers = Set(owner.segments.map(\.itemIdentifier)) }
  }
}

extension MacToolbarHost {
  func toolbarImmovableItemIdentifiers(_ toolbar: NSToolbar) -> Set<NSToolbarItem.Identifier> {
    Set(toolbar.items.map(\.itemIdentifier).filter { !$0.rawValue.hasPrefix("exact.command.") })
  }

  var savedToolbar: NSToolbar { (toolbar as? MacPageToolbar)?.saved ?? toolbar }

  @MainActor func projectPage(_ window: NSWindow) {
    guard toolbar.allowsUserCustomization else { return }
    if let page = toolbar as? MacPageToolbar {
      page.apply(page.saved, self)
    } else if showBackButton || searchItem != nil || !segments.isEmpty
      || macSidebarItems(self) != nil
      || items.contains(where: { !$0.isCommand })
    {
      let page = MacPageToolbar(self)
      toolbar = page
      showMacToolbar(window, page, true)
      page.apply(page.saved, self)
      page.connect()
    }
  }
}
