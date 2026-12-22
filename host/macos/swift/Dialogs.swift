import AppKit
import Foundation

/// Serialize presentations on each window outside CATransaction. A child sheet
/// can present its own dialog while its parent waits for it to close (LLP 1252).
final class MacSheetTransitions {
  typealias Transition = (@escaping () -> Void) -> Void
  private var queues: [ObjectIdentifier: [Transition]] = [:]
  private var onIdle: (() -> Void)?

  // The logical dialog can disappear a turn before AppKit releases its presenter.
  func waitForDismissal(_ resume: @escaping () -> Void) -> Bool {
    guard !queues.isEmpty else { return false }
    onIdle = resume
    return true
  }

  func enqueue(on presenter: NSWindow, _ op: @escaping Transition) {
    let key = ObjectIdentifier(presenter)
    if queues[key] != nil {
      queues[key]?.append(op)
    } else {
      queues[key] = []
      performImmediate(key, op)
    }
  }

  private func performImmediate(_ key: ObjectIdentifier, _ op: @escaping Transition) {
    CFRunLoopPerformBlock(CFRunLoopGetMain(), CFRunLoopMode.commonModes.rawValue) { [weak self] in
      op {
        guard let self else { return }
        if let next = self.queues[key]?.first {
          self.queues[key]?.removeFirst()
          self.performImmediate(key, next)
          return
        }
        self.queues[key] = nil
        if self.queues.isEmpty, let resume = self.onIdle {
          self.onIdle = nil
          DispatchQueue.main.async { resume() }
        }
      }
    }
    CFRunLoopWakeUp(CFRunLoopGetMain())
  }

  // End the sheet after any dialog it presents has left the screen.
  func end(_ sheet: NSWindow) {
    enqueue(on: sheet) { done in
      sheet.sheetParent?.endSheet(sheet)
      done()
    }
  }
}

struct MacDialogActionSpec: Equatable {
  let node, generation: UInt32
  let title: String
  let enabled, destructive: Bool
}

extension Snapshot {
  func dialogTarget(_ id: UInt32) -> ExactSceneTarget? {
    node(id).map { .init(revision: header.revision, node: id, generation: $0.generation) }
  }

  func commandedDialog(_ id: UInt32) -> ExactSceneDialog? {
    guard let row: ExactSceneDialog = row(id, .dialog), row.commanded != 0 else { return nil }
    return row
  }

  func alertAction(_ id: UInt32, in dialog: UInt32) -> MacDialogActionSpec? {
    guard let part: ExactSceneDialogPart = row(id, .dialogpart), part.owner == dialog,
      part.part == 4, let node = node(id)
    else { return nil }
    let name = name(id)
    let label = name.isEmpty ? text(id) : name
    return MacDialogActionSpec(
      node: id, generation: node.generation, title: label.isEmpty ? "OK" : label,
      enabled: node.flags & SceneFlag.disabled == 0 && !inert(id), destructive: part.style == 2)
  }

  func dialogAttributes(_ row: ExactSceneDialog) -> (title: String, detents: String) {
    let text = sideText(row.node, .dialog)
    if row.has_detents != 0 { return (name(row.node), text) }
    return (text.isEmpty ? name(row.node) : text, "")
  }
}

final class MacDialogOpening {
  let node, generation, kind: UInt32
  weak var surface: NSView?
  weak var window: NSWindow?
  var actions: [MacDialogActionSpec] = []
  var prompt: ExactSceneTarget?
  var hiding = false
  var detach: (() -> Void)?
  var height: MacSheetHeight = .automatic(0)

  init(node: UInt32, generation: UInt32, kind: UInt32) {
    (self.node, self.generation, self.kind) = (node, generation, kind)
  }

  func matches(_ snapshot: Snapshot) -> Bool {
    snapshot.node(node)?.generation == generation && snapshot.commandedDialog(node)?.kind == kind
  }
}

@MainActor func trimMacDialogCaches(_ host: SessionView) {
  (host.dialogHostStorage as? MacDialogHost)?.trimForIdle()
}

final class MacDialogHost {
  weak var host: SessionView?
  let transitions = MacSheetTransitions()
  private let background: Bool

  init(background: Bool = ProcessInfo.processInfo.arguments.contains("--exact-background")) {
    self.background = background
  }

  private var openSheets: [UInt32: NSWindow] = [:], openBackgroundOverlays: [UInt32: NSView] = [:]
  private(set) var openAlerts: [UInt32: MacDialogOpening] = [:]
  private struct Popover: Equatable {
    let dialog, generation: UInt32, invoker, invokerGeneration: UInt32?
  }
  let nativePopovers = MacPopoverHost()
  private var toggles: [(opening: MacDialogOpening, old: String, new: String)] = []
  private var openPopovers: [UInt32: Popover] = [:], pendingClose: [UInt32: UInt64] = [:]
  private var lastDismissal: (popover: Popover, time: TimeInterval)?
  private var stack: [MacDialogOpening] = []
  private var requestSeq: UInt64 = 0
  private(set) var presentedCount = 0

  var openDialogCount: Int { openSheets.count + openAlerts.count + openPopovers.count }
  var openDialogIds: Set<UInt32> {
    openDialogCount == 0 ? [] : Set(openSheets.keys).union(openAlerts.keys).union(openPopovers.keys)
  }
  func isOpenDialog(_ id: UInt32) -> Bool {
    openSheets[id] != nil || openAlerts[id] != nil || openPopovers[id] != nil
  }
  var inputWindow: NSWindow? {
    stack.last.flatMap { openAlerts[$0.node]?.window ?? host?.views[$0.node]?.window }
  }
  func requestCloseTopmost() {
    if let top = stack.last { requestCloseDialog(top.node) }
  }

  func containsDescendant(_ nodeId: UInt32, in snapshot: Snapshot) -> Bool {
    guard openDialogCount > 0 else { return false }
    var at = Int64(nodeId)
    while at >= 0 {
      if isOpenDialog(UInt32(at)) { return true }
      at = snapshot.parent(UInt32(at))
    }
    return false
  }

  /// AppKit owns placement of a sheet, popover or alert accessory while presented.
  func isExternallyHostedDialog(_ id: UInt32) -> Bool {
    openSheets[id] != nil || openPopovers[id] != nil
      || (macosHasPromptFields && openAlerts.values.contains { $0.prompt?.node == id })
  }

  func applyDialogCommands(_ commands: [MacDialogCommand]) {
    for command in commands {
      guard let host, !host.retired, let snapshot = host.snapshot else { return }
      let id = command.target
      if command.action == 4 || command.action == 5 {
        guard snapshot.node(id)?.generation == command.generation,
          snapshot.commandedDialog(id)?.kind == 3
        else { continue }
      }
      let source = command.action == 4 && command.source != 0 ? command.source : nil
      if let source, snapshot.node(source)?.generation != command.sourceGeneration { continue }
      runCommand(command.action, id, source, explicit: true)
    }
  }

  func retirePopovers() {
    toggles.removeAll()
    for id in Array(openPopovers.keys) { dismissDialog(id, notifyClose: false, retiring: true) }
    lastDismissal = nil
  }

  // A native presentation can cover a pressed row without publishing a new scene.
  private func cancelPointer() { MainActor.assumeIsolated { host?.pointerInput.cancel() } }

  private func present(_ opening: MacDialogOpening) {
    cancelPointer()
    presentedCount += 1
    stack.append(opening)
    reportPresentedStack()
  }

  private func reportPresentedStack() {
    stack.removeAll { !isOpenDialog($0.node) }
    host?.keyViewLoopDirty = true
    guard let host, !host.retired, let session = host.session else { return }
    pendingClose = pendingClose.filter { isOpenDialog($0.key) }
    if !publishAppDialogStack(session, stack.map(\.node)) {
      // Retry with the current stack if input filled the worker queue.
      DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(1)) { [weak self] in
        self?.reportPresentedStack()
      }
    }
  }

  // A covering content view extends under the title bar. Native sheets start below it.
  private func availableHeight(in surface: NSView) -> CGFloat {
    guard !background, let window = surface.window else { return surface.bounds.height }
    return min(surface.frame.height, window.contentLayoutRect.height)
  }

  /// Release the old container before the applier configures or reuses its view.
  func syncDialogs(in snapshot: Snapshot, revision: Revision) {
    for opening in stack {
      let id = opening.node
      guard opening.matches(snapshot), let node = snapshot.node(id) else {
        dismissDialog(id, notifyClose: false, retiring: true)
        continue
      }
      if macosHasPromptFields, let prompt = opening.prompt,
        snapshot.node(prompt.node)?.generation != prompt.generation
      {
        dismissDialog(id, notifyClose: false)
        continue
      }
      if opening.kind == 3 {
        // The scene applier skips externally hosted views.
        nativePopovers.resize(id, to: node.frame.size)
        continue
      }
      guard let sheet = openSheets[id], let surface = opening.surface else { continue }
      if let row = revision.dialogs.first(where: { $0.node == id }) {
        let (title, detents) = snapshot.dialogAttributes(row)
        guard let height = MacSheetHeight(detents, initial: CGFloat(node.height)) else {
          host?.presentRefusal("Invalid sheet height. Publish the admitted navigationDetent.")
          continue
        }
        if sheet.title != title { sheet.title = title }
        // A title or grabber change keeps the opening height.
        if case .automatic = height, case .automatic = opening.height { continue }
        opening.height = height
      } else if case .automatic = opening.height {
        continue
      }
      if let scrim = openBackgroundOverlays[id], let content = host?.views[id],
        let card = content.superview
      {
        let height = opening.height.resolve(
          content: CGFloat(node.height), available: availableHeight(in: surface))
        let frame = sheetCardFrame(scrim.bounds, card.frame.width, height)
        guard card.frame != frame else { continue }
        card.frame = frame
        content.frame = card.bounds
        card.layer?.shadowPath = sheetShadow(card.bounds)
      } else {
        resizeSheet(sheet, opening, content: CGFloat(node.height))
      }
    }
  }

  func resizeSheet(_ sheet: NSWindow, _ opening: MacDialogOpening, content: CGFloat) {
    guard let surface = opening.surface, let pane = sheet.contentView else { return }
    let insets = pane.safeAreaInsets
    let height = opening.height.resolve(
      content: content, available: availableHeight(in: surface),
      clearance: insets.top + insets.bottom)
    // AppKit aligns window frames to backing pixels.
    let target = PixelGrid(scale: sheet.backingScaleFactor).snap(height)
    if pane.bounds.height != target {
      sheet.setContentSize(NSSize(width: pane.bounds.width, height: target))
    }
  }

  /// Handle pressing an invoker (`commandfor` / `command`) or a dialog action part (`part == 4`).
  func handleInvokerOrPart(_ buttonId: UInt32, _ snapshot: Snapshot, _ mouseValue: String) -> Bool {
    let inv: ExactSceneInvocation? = snapshot.row(buttonId, .invocation)
    let part: ExactSceneDialogPart? = snapshot.row(buttonId, .dialogpart)
    let partOwner = part?.part == 4 ? part?.owner : nil
    guard partOwner != nil || inv != nil,
      let host, let session = host.session, let target = snapshot.dialogTarget(buttonId)
    else { return false }

    let opening = partOwner.flatMap { id in stack.first { $0.node == id } }
    let targetGeneration = inv.flatMap { snapshot.node($0.target)?.generation }
    // Native event wire: activate = 0.
    if postAppNativeEvent(session, target, 0, mouseValue, snapshot) { host.take() }
    if let owner = partOwner {
      // Taking the action can close and reopen this dialog.
      guard let opening, stack.contains(where: { $0 === opening }) else { return true }
      // A sheet button can edit the open dialog. Only an explicit command closes it.
      if opening.kind != 1 {
        runCommand(opening.kind == 3 ? 5 : 2, owner, buttonId, explicit: false)
        return true
      }
    }
    guard let tgt = inv?.target, var cmd = inv?.command, !host.retired, let current = host.snapshot,
      current.node(buttonId)?.generation == target.generation,
      let targetGeneration, current.node(tgt)?.generation == targetGeneration
    else { return true }
    // Resolve toggle-popover against the stack left by the action.
    if cmd == 6 { cmd = isOpenDialog(tgt) ? 5 : 4 }
    runCommand(cmd, tgt, buttonId, explicit: false)
    return true
  }

  private func runCommand(_ cmd: UInt32, _ id: UInt32, _ source: UInt32?, explicit: Bool) {
    guard let host else { return }
    switch cmd {
    case 1, 4:  // show-modal / show-popover
      // A hide followed by a show replaces the opening even while a copy is pending.
      if stack.contains(where: { $0.node == id && $0.hiding }) {
        dismissDialog(id, notifyClose: true)
      }
      showDialog(id, invoker: source, explicit: explicit)
    case 5 where host.window?.isVisible == false && stack.last?.node == id:
      guard let panel = stack.last, !panel.hiding else { return }
      panel.hiding = true
      afterClipboardWrites(host) { [weak self] in
        guard let self, self.stack.contains(where: { $0 === panel }) else { return }
        self.dismissDialog(id, notifyClose: true)
      }
    case 2, 5:  // close / hide-popover
      dismissDialog(id, notifyClose: true)
    case 3 where !explicit:  // request-close (checks `cancel` / `preventDefault()`)
      requestCloseDialog(id)
    default:
      break
    }
  }

  func finishAlert(_ presentation: MacDialogOpening, _ response: NSApplication.ModalResponse) {
    let id = presentation.node
    guard openAlerts[id] === presentation else { return }
    // A change-only field can still hold the draft when AppKit reports the button.
    presentation.window?.makeFirstResponder(nil)
    guard openAlerts[id] === presentation else { return }
    presentation.window = nil
    let index = response.rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
    if presentation.actions.indices.contains(index), let host {
      let action = presentation.actions[index]
      _ = host.performAccessiblePress(action.node) {
        action.enabled && self.openAlerts[id] === presentation
          && host.snapshot?.alertAction(action.node, in: id) == action
      }
    }
    // AppKit already closed the sheet even if its action became unavailable.
    if openAlerts[id] === presentation { dismissDialog(id, notifyClose: true) }
  }

  func showDialog(_ dialogId: UInt32, invoker: UInt32?, explicit: Bool = false) {
    guard let host, !host.retired, let snapshot = host.snapshot,
      !isOpenDialog(dialogId), let spec = snapshot.commandedDialog(dialogId),
      let node = snapshot.node(dialogId)
    else { return }

    let parent = stack.last { openSheets[$0.node] != nil }
    let sheet = background ? nil : parent.flatMap { openSheets[$0.node] }
    let presenter = sheet ?? host.routeSheets.front ?? host.window
    let opening = MacDialogOpening(node: dialogId, generation: node.generation, kind: spec.kind)
    let (title, detents) = snapshot.dialogAttributes(spec)
    let size = node.frame.size
    if spec.kind == 0 || spec.kind == 2 {
      let alert = background || presenter == nil ? nil : NSAlert()
      var message: [String] = []
      for id in snapshot.subtree(snapshot.children(dialogId)) {
        let kind = snapshot.node(id).flatMap { SceneKind(rawValue: $0.kind) }
        let part: ExactSceneDialogPart? = snapshot.row(id, .dialogpart)
        if macosHasPromptFields, spec.kind == 0, kind == .field, let alert {
          installMacPrompt(host, opening, alert, id)
        } else if part?.part == 2 || (kind == .text && snapshot.parent(id) == dialogId) {
          let text = snapshot.text(id)
          if !text.isEmpty { message.append(text) }
        } else if part?.part == 4, let action = snapshot.alertAction(id, in: dialogId) {
          opening.actions.append(action)
          let button = alert?.addButton(withTitle: action.title)
          button?.isEnabled = action.enabled
          button?.hasDestructiveAction = action.destructive
        }
      }
      openAlerts[dialogId] = opening
      present(opening)
      guard let alert, let window = presenter else { return }
      alert.alertStyle = opening.actions.contains(where: \.destructive) ? .critical : .informational
      alert.messageText = title.isEmpty ? "Alert" : title
      alert.informativeText = message.joined(separator: "\n")
      if opening.actions.isEmpty { alert.addButton(withTitle: "OK") }
      opening.window = alert.window
      transitions.enqueue(on: window) { [weak self, weak window] done in
        guard let self, let window, self.openAlerts[dialogId] === opening else { return done() }
        alert.beginSheetModal(for: window) { response in
          self.finishAlert(opening, response)
          done()
        }
      }
      return
    }

    func focusInitialField() {
      // An offscreen popover can accept focus without a field delegate callback.
      host.applyMacAutofocus(
        snapshot.subtree([dialogId]), in: snapshot, notifyEngine: spec.kind == 3)
    }

    let surface = presenter?.contentView ?? host
    if spec.kind == 3 {
      guard let content = host.views[dialogId] else { return }
      let popover = Popover(
        dialog: dialogId, generation: node.generation, invoker: invoker,
        invokerGeneration: invoker.flatMap { snapshot.node($0)?.generation })
      // A transient dismissal can pass the click on to the same invoker.
      // Decline that reopen before exposing the content or publishing the stack.
      if !explicit, invoker != nil, let lastDismissal, popover == lastDismissal.popover,
        ProcessInfo.processInfo.systemUptime - lastDismissal.time < 0.25
      {
        return
      }
      var anchor: MacPopoverHost.Anchor = (surface, surface.bounds)
      if let id = invoker {
        let status = background && !explicit ? nil : macStatusButton(host, id)
        if let view = status ?? host.views[id] {
          anchor = (view, view.bounds)
        } else {
          guard let node = snapshot.node(id), snapshot.tier(node) == .nothing else { return }
          let placement = host.placement(id, in: snapshot)
          anchor = (placement.parent, placement.frame)
        }
        let visible = anchor.view.window != nil && !anchor.view.isHiddenOrHasHiddenAncestor
        guard !explicit || (visible && !anchor.rect.isEmpty && !snapshot.inert(id)) else { return }
      }
      lastDismissal = nil
      openPopovers[dialogId] = popover
      host.prepareDialogGlass(dialogId)
      content.isHidden = false
      if background {
        let w = max(180, size.width > 0 ? size.width : 280)
        let h = max(80, size.height > 0 ? size.height : 180)
        let anchorRect =
          invoker == nil
          ? NSRect(origin: sheetCardFrame(surface.bounds, w, h).origin, size: .zero)
          : anchor.view.convert(anchor.rect, to: surface)
        let x = floor(max(8, min(surface.bounds.width - w - 8, anchorRect.minX)))
        let y = floor(max(8, min(surface.bounds.height - h - 8, anchorRect.maxY + 6)))
        let frame = NSRect(x: x, y: y, width: w, height: h)
        let overlay = backgroundCard(content, cardFrame: frame, popover: true)
        surface.addSubview(overlay)
        openBackgroundOverlays[dialogId] = overlay
      } else {
        content.setFrameSize(size)
        let page = macPopoverContent(host, content, anchor.view)
        if !explicit { activateClipboardPopover(host, anchor.view) }
        let shown = nativePopovers.show(
          dialogId, content: page, anchor: anchor, transient: spec.closedby == 2
        ) {
          [weak self] id in
          self?.popoverClosedByPlatform(id)
        }
        guard shown else { return dismissDialog(dialogId, notifyClose: false) }
      }
      host.resnapDescendants(dialogId, in: snapshot)
      present(opening)
      notifyToggle(opening, open: true)
      focusInitialField()
      return
    }

    guard let parentWin = presenter, let content = host.views[dialogId] else { return }
    let w = max(240, size.width > 0 ? size.width : 360)
    guard let height = MacSheetHeight(detents, initial: size.height) else {
      host.presentRefusal("Invalid sheet height. Publish the admitted navigationDetent.")
      return
    }
    // A preview draws every scrim over the document, but a nested sheet
    // takes its height from the parent card just as it does in a window.
    let sizingSurface = (background ? parent.flatMap { host.views[$0.node] } : nil) ?? surface
    (opening.surface, opening.height) = (sizingSurface, height)
    let h = height.resolve(content: size.height, available: availableHeight(in: sizingSurface))
    let frame = NSRect(x: 0, y: 0, width: w, height: h)
    let sheetWin: NSWindow
    if let panel = macGlassPanel(self, dialogId, snapshot, frame) {
      sheetWin = panel
    } else {
      sheetWin = NSWindow(
        contentRect: frame, styleMask: [.titled, .closable], backing: .buffered, defer: background)
      (sheetWin.isOpaque, sheetWin.backgroundColor) = (true, NSColor.windowBackgroundColor)
    }
    (sheetWin.isReleasedWhenClosed, sheetWin.title) = (false, title)
    sheetWin.appearance = parentWin.appearance ?? host.appearance ?? parentWin.effectiveAppearance
    openSheets[dialogId] = sheetWin
    host.prepareDialogGlass(dialogId)
    present(opening)
    if background && !(sheetWin is NSPanel) {
      // In a capture, draw the shadow outside the clipped card.
      let scrim = NSView(frame: surface.bounds)
      (scrim.wantsLayer, scrim.autoresizingMask) = (true, [.width, .height])
      scrim.layer?.backgroundColor = NSColor(white: 0, alpha: 0.36).cgColor
      scrim.layer?.zPosition = 9_999
      scrim.addSubview(backgroundCard(content, cardFrame: sheetCardFrame(surface.bounds, w, h)))
      surface.addSubview(scrim)
      openBackgroundOverlays[dialogId] = scrim
      return focusInitialField()
    }
    // Keep the scene's flipped coordinates and layer backing when AppKit installs the sheet.
    let container = MainActor.assumeIsolated { dialogPane(host, opening, frame) }
    (container.wantsLayer, container.autoresizingMask) = (true, [.width, .height])
    content.removeFromSuperview()
    (content.isHidden, content.frame, content.autoresizingMask) = (false, frame, [.width, .height])
    container.addSubview(content)
    sheetWin.contentView = container
    host.resnapDescendants(dialogId, in: snapshot)
    refreshSheetSubtreeDisplay(content)
    focusInitialField()
    if background { return }
    transitions.enqueue(on: parentWin) {
      [weak self, weak parentWin, weak sheetWin, weak content] done in
      guard let self, let parentWin, let sheetWin, self.openSheets[dialogId] === sheetWin else {
        return done()
      }
      parentWin.beginSheet(sheetWin) { _ in
        // An immediate reopen can have a new sheet for the same scene id.
        if self.openSheets[dialogId] === sheetWin {
          self.dismissDialog(dialogId, notifyClose: true)
        }
        done()
      }
      sheetWin.contentView?.needsLayout = true
      if let content { refreshSheetSubtreeDisplay(content) }
    }
  }

  func popoverClosedByPlatform(_ dialogId: UInt32) {
    guard let popover = openPopovers[dialogId] else { return }
    lastDismissal = (popover, ProcessInfo.processInfo.systemUptime)
    dismissDialog(dialogId, notifyClose: true)
  }

  /// True when the host posted the request to an open dialog, even if its `cancel` handler then
  /// keeps the dialog open.
  @discardableResult
  func requestCloseDialog(_ dialogId: UInt32) -> Bool {
    guard let host, let session = host.session, let snapshot = host.snapshot,
      let target = snapshot.dialogTarget(dialogId), isOpenDialog(dialogId)
    else { return false }
    if snapshot.commandedDialog(dialogId)?.closedby == 0 { return false }
    requestSeq += 1
    let reqId = requestSeq
    // Native event wire: request-close = 2.
    guard postAppNativeEventWithRequest(session, target, 2, reqId, "", snapshot) else {
      return false
    }
    pendingClose[dialogId] = reqId
    host.take()
    if let allowed = queryAppNativeDecisionAllowed(session, reqId, dialogId) {
      resolveClose(dialogId, request: reqId, generation: target.generation, allowed: allowed)
    }
    return true
  }

  func resolveClose(_ id: UInt32, request: UInt64, generation: UInt32, allowed: Bool) {
    guard pendingClose[id] == request else { return }
    pendingClose.removeValue(forKey: id)
    if allowed, host?.snapshot?.node(id)?.generation == generation, isOpenDialog(id) {
      dismissDialog(id, notifyClose: true)
    }
  }

  func dismissDialog(_ dialogId: UInt32, notifyClose: Bool, retiring: Bool = false) {
    if let index = stack.lastIndex(where: { $0.node == dialogId }) {
      if stack[index].kind == 1 {
        for child in stack[(index + 1)...].reversed() {
          dismissDialog(child.node, notifyClose: false)
        }
      } else if stack[index].kind == 3, !retiring {
        notifyToggle(stack[index], open: false)
      }
    }
    let alert = openAlerts.removeValue(forKey: dialogId)
    let sheetWin = openSheets.removeValue(forKey: dialogId)
    let popover = openPopovers.removeValue(forKey: dialogId)
    if stack.last?.node == dialogId { cancelPointer() }
    guard alert != nil || sheetWin != nil || popover != nil else { return }
    stack.first { $0.node == dialogId }?.detach?()
    sheetWin?.makeFirstResponder(nil)
    if !background, let window = alert?.window ?? sheetWin { transitions.end(window) }
    if popover != nil { nativePopovers.close(dialogId) }
    // A replacement scene owns the visibility of a retired dialog.
    if retiring { host?.views[dialogId]?.isHidden = false }
    let id = macosHasPromptFields ? alert?.prompt?.node ?? dialogId : dialogId
    if let host, let scene = host.snapshot, let content = host.views[id], scene.node(id) != nil,
      id != dialogId || (!retiring && alert == nil)
    {
      content.removeFromSuperview()
      if id == dialogId { content.isHidden = true }
      host.placement(id, in: scene).parent.addSubview(content)
      host.resnapDescendants(dialogId, in: scene)
    }
    openBackgroundOverlays.removeValue(forKey: dialogId)?.removeFromSuperview()
    reportPresentedStack()
    if notifyClose { notify(dialogId, .close, "") }
  }

  // A single turn can close and reopen the same mount. Preserve its first
  // old state and final new state, including a round trip (LLP 1021).
  private func notifyToggle(_ opening: MacDialogOpening, open: Bool) {
    guard macosHasToggleEvents else { return }
    let next = open ? "open" : "closed"
    if toggles.isEmpty {
      DispatchQueue.main.async { [weak self] in self?.deliverToggles() }
    } else if let i = toggles.firstIndex(where: {
      $0.opening.node == opening.node && $0.opening.generation == opening.generation
    }) {
      toggles[i].new = next
      return
    }
    toggles.append((opening, open ? "closed" : "open", next))
  }

  private func deliverToggles() {
    let batch = toggles
    toggles.removeAll()
    for (opening, old, new) in batch where host?.snapshot.map(opening.matches) == true {
      notify(opening.node, .toggle, "\(old),\(new)")
    }
  }

  private func notify(_ id: UInt32, _ event: SceneNativeEvent, _ value: String) {
    guard let host, !host.retired, let session = host.session, let snapshot = host.snapshot,
      let target = snapshot.dialogTarget(id)
    else { return }
    if postAppNativeEvent(session, target, event.rawValue, value, snapshot), !macCoreOffMain {
      host.take()
    }
  }

  @MainActor func trimForIdle() {
    compactMacDict(&openSheets, floor: 16)
    compactMacDict(&openBackgroundOverlays, floor: 16)
    compactMacDict(&openAlerts, floor: 16)
    compactMacDict(&openPopovers, floor: 16)
    compactMacDict(&pendingClose, floor: 16)
    compactMacArray(&stack, floor: 16)
    compactMacArray(&toggles, floor: 16)
  }
}

private func dialogPane<T: NSView>(_ host: T, _ opening: MacDialogOpening, _ frame: NSRect)
  -> NSView
{ MacSheetContainerView(frame: frame) }
private final class MacSheetContainerView: NSView { override var isFlipped: Bool { true } }
private func sheetCardFrame(_ bounds: NSRect, _ width: CGFloat, _ height: CGFloat) -> NSRect {
  NSRect(
    x: floor(max(0, (bounds.width - width) * 0.5)),
    y: floor(max(0, (bounds.height - height) * 0.5)), width: width, height: height)
}
private func sheetShadow(_ bounds: NSRect, radius: CGFloat = 12) -> CGPath {
  CGPath(roundedRect: bounds, cornerWidth: radius, cornerHeight: radius, transform: nil)
}

private func backgroundCard(_ content: NSView, cardFrame: NSRect, popover: Bool = false) -> NSView {
  let shadowHost = NSView(frame: cardFrame)
  let radius: CGFloat = popover ? 10 : 12
  shadowHost.wantsLayer = true
  if let layer = shadowHost.layer {
    if popover { layer.zPosition = 9_998 }
    (layer.shadowColor, layer.shadowOpacity) = (NSColor.black.cgColor, popover ? 0.22 : 0.28)
    (layer.shadowRadius, layer.shadowOffset) = (
      popover ? 12 : 18, CGSize(width: 0, height: popover ? -4 : -8)
    )
    layer.shadowPath = sheetShadow(shadowHost.bounds, radius: radius)
  }
  content.removeFromSuperview()
  (content.isHidden, content.frame) = (false, shadowHost.bounds)
  content.layer?.cornerRadius = max(content.layer?.cornerRadius ?? 0, radius)
  content.layer?.cornerCurve = .continuous
  content.layer?.masksToBounds = true
  shadowHost.addSubview(content)
  return shadowHost
}

private func refreshSheetSubtreeDisplay(_ view: NSView) {
  (view.needsLayout, view.needsDisplay) = (true, true)
  if view is SceneBoxView || view is SceneTextView { view.updateLayer() }
  view.subviews.forEach(refreshSheetSubtreeDisplay)
}
