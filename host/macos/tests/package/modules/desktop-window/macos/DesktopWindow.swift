import AppKit
import ExactAppModules

final class DesktopWindowModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [RoutePanel.tag: RoutePanel.factory { RoutePanel(owner: $0, events: $1) }]
  }

  fileprivate var names = Set<String>()
}

private final class RouteContainer: NSView {
  override func willRemoveSubview(_ subview: NSView) {
    window?.orderOut(nil)
    super.willRemoveSubview(subview)
  }
}

extension NSScreen {
  fileprivate var panelDisplayID: CGDirectDisplayID? {
    deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? CGDirectDisplayID
  }
}

private final class RouteWindow: NSPanel {
  private(set) var handlingDrag = false

  override func sendEvent(_ event: NSEvent) {
    // AppKit can start tracking the drag inside the mouse-down handler.
    let previous = handlingDrag
    handlingDrag = event.type == .leftMouseDown || event.type == .leftMouseDragged
    defer { handlingDrag = previous }
    super.sendEvent(event)
  }
}

private final class PanelMount: NSView {
  weak var initialPlacement: PanelAnchor?

  override func viewDidMoveToWindow() {
    super.viewDidMoveToWindow()
    guard let screen = window?.screen else { return }
    initialPlacement?.open(on: screen)
    initialPlacement = nil
  }
}

@MainActor private final class PanelAnchor: NSObject {
  let anchor: PanelEdge
  let inset: CGFloat
  private let panel: RouteWindow
  private var display: CGDirectDisplayID?

  init(_ panel: RouteWindow, anchor: PanelEdge, inset: CGFloat) {
    self.panel = panel
    self.anchor = anchor
    self.inset = inset
    display = panel.screen?.panelDisplayID
    super.init()
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(reposition), name: NSWindow.didResizeNotification, object: panel)
    center.addObserver(
      self, selector: #selector(reposition),
      name: NSApplication.didChangeScreenParametersNotification, object: nil)
    center.addObserver(
      self, selector: #selector(releaseAnchor), name: NSWindow.willMoveNotification, object: panel)
    reposition()
  }

  deinit { NotificationCenter.default.removeObserver(self) }

  @objc private func releaseAnchor() {
    guard panel.handlingDrag else { return }
    active = false
    // Keep the last request so a route update cannot reattach a dragged panel.
    NotificationCenter.default.removeObserver(self)
  }

  private var active = true

  func open(on screen: NSScreen) {
    display = screen.panelDisplayID
    reposition()
  }

  @objc func reposition() {
    guard active else { return }
    let screens = NSScreen.screens.map { PanelScreen(id: $0.panelDisplayID, work: $0.visibleFrame) }
    guard
      let target = anchor.place(on: screens, display: display, size: panel.frame.size, inset: inset)
    else { return }
    display = target.display
    if target.origin != panel.frame.origin { panel.setFrameOrigin(target.origin) }
  }
}

private final class RoutePanel: LocalDesktopWindow_RoutePanel {
  let owner: DesktopWindowModule
  let mount = PanelMount()
  let container = RouteContainer()
  var name: String?
  var panel: RouteWindow?
  var placement: PanelAnchor?
  override var view: NSView { mount }

  init(owner: DesktopWindowModule, events: ExactNativeEvents) {
    self.owner = owner
    super.init(events: events)
  }

  override func update(_ props: Props) throws {
    let size = NSSize(width: props.panelWidth ?? 200, height: props.panelHeight ?? 48)
    guard size.width.isFinite, size.width > 0, size.height.isFinite, size.height > 0 else {
      throw NSError(
        domain: "route-panel", code: 3,
        userInfo: [NSLocalizedDescriptionKey: "Choose positive panelWidth and panelHeight values."])
    }
    let anchor = props.anchor.flatMap(PanelEdge.init(rawValue:))
    let inset = CGFloat(props.anchorInset ?? 0)
    guard props.anchor == nil || props.anchor == "none" || anchor != nil,
      inset.isFinite, inset >= 0
    else {
      throw NSError(
        domain: "route-panel", code: 2,
        userInfo: [
          NSLocalizedDescriptionKey:
            "Choose an edge, a corner such as top-right, or none for anchor and a nonnegative anchorInset."
        ])
    }
    let clear = props.chrome == "clear"
    guard props.chrome == nil || clear || props.chrome == "utility",
      props.level == nil || props.level == "floating" || props.level == "statusBar",
      !props.panelName.isEmpty, name == props.panelName || !owner.names.contains(props.panelName)
    else {
      throw NSError(
        domain: "route-panel", code: 1,
        userInfo: [
          NSLocalizedDescriptionKey:
            "Choose a unique panelName, utility or clear chrome and floating or statusBar level."
        ])
    }
    if panel == nil { container.setFrameSize(size) }
    try owner.context.setRoute(props.route, in: container)
    if let name { owner.names.remove(name) }
    name = props.panelName
    owner.names.insert(props.panelName)
    let style: NSWindow.StyleMask =
      clear
      ? [.borderless, .nonactivatingPanel] : [.titled, .utilityWindow, .nonactivatingPanel]
    let window =
      panel
      ?? RouteWindow(
        contentRect: container.bounds, styleMask: style, backing: .buffered, defer: false)
    let changedStyle = window.styleMask != style
    let opening = panel == nil
    if changedStyle { window.styleMask = style }
    window.title = props.panelName
    window.isOpaque = !clear
    window.backgroundColor = clear ? .clear : .windowBackgroundColor
    window.hasShadow = !clear
    window.level = props.level == "statusBar" ? .statusBar : .floating
    window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    window.hidesOnDeactivate = false
    window.isMovableByWindowBackground = true
    let changedSize = container.bounds.size != size
    if opening {
      panel = window
      window.isReleasedWhenClosed = false
      window.contentView = container
      window.center()
    } else if changedSize {
      window.setContentSize(size)
    }
    if placement?.anchor != anchor || (anchor != nil && placement?.inset != inset) {
      placement = anchor.map { PanelAnchor(window, anchor: $0, inset: inset) }
      if opening { mount.initialPlacement = placement }
    } else if changedStyle || changedSize {
      placement?.reposition()
    }
    if !window.isVisible { window.orderFrontRegardless() }
  }

  override func destroy() {
    placement = nil
    panel?.orderOut(nil)
    panel?.contentView = nil
    panel = nil
    try? owner.context.setRoute(nil, in: container)
    if let name { owner.names.remove(name) }
    name = nil
  }
}
