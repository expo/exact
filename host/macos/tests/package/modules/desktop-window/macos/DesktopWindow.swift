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

@MainActor private final class PanelAnchor: NSObject {
  enum Anchor: String {
    case left, right, top, bottom
    case topLeft = "top-left"
    case topRight = "top-right"
    case bottomLeft = "bottom-left"
    case bottomRight = "bottom-right"
  }

  let anchor: Anchor
  let inset: CGFloat
  private let panel: NSPanel
  private var display: CGDirectDisplayID?

  init(_ panel: NSPanel, anchor: Anchor, inset: CGFloat) {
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

  @objc private func releaseAnchor() {
    // Keep the last request so a route update cannot reattach a dragged panel.
    NotificationCenter.default.removeObserver(self)
  }

  @objc private func reposition() {
    let screens = NSScreen.screens
    guard let target = screens.first(where: { $0.panelDisplayID == display }) ?? screens.first
    else { return }
    display = target.panelDisplayID
    let frame = panel.frame
    let work = target.visibleFrame
    let x: CGFloat
    let y: CGFloat
    switch anchor {
    case .left, .topLeft, .bottomLeft: x = work.minX + inset
    case .right, .topRight, .bottomRight: x = work.maxX - inset - frame.width
    case .top, .bottom: x = work.midX - frame.width / 2
    }
    switch anchor {
    case .top, .topLeft, .topRight: y = work.maxY - inset - frame.height
    case .bottom, .bottomLeft, .bottomRight: y = work.minY + inset
    case .left, .right: y = work.midY - frame.height / 2
    }
    let point = NSPoint(x: x.rounded(), y: y.rounded())
    if point != frame.origin { panel.setFrameOrigin(point) }
  }
}

private final class RoutePanel: LocalDesktopWindow_RoutePanel {
  let owner: DesktopWindowModule
  let mount = NSView()
  let container = RouteContainer()
  var name: String?
  var panel: NSPanel?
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
    let anchor = props.anchor.flatMap(PanelAnchor.Anchor.init(rawValue:))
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
      ?? NSPanel(
        contentRect: container.bounds, styleMask: style, backing: .buffered, defer: false)
    if window.styleMask != style { window.styleMask = style }
    window.title = props.panelName
    window.isOpaque = !clear
    window.backgroundColor = clear ? .clear : .windowBackgroundColor
    window.hasShadow = !clear
    window.level = props.level == "statusBar" ? .statusBar : .floating
    window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    window.hidesOnDeactivate = false
    window.isMovableByWindowBackground = true
    if panel == nil {
      panel = window
      window.isReleasedWhenClosed = false
      window.contentView = container
      window.center()
    } else if container.bounds.size != size {
      window.setContentSize(size)
    }
    if placement?.anchor != anchor || placement?.inset != inset {
      placement = anchor.map { PanelAnchor(window, anchor: $0, inset: inset) }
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
