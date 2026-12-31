import SwiftUI

@available(macOS 26, *)
private struct StudySplit: View {
  var body: some View {
    NavigationSplitView {
      List(selection: .constant("Study")) {
        Section { Label("Study", systemImage: "folder").badge(42).tag("Study") }
      }
      .listStyle(.sidebar)
      .navigationSplitViewColumnWidth(320)
    } detail: {
      Text("Study")
    }
  }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard #available(macOS 26, *) else { return }
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    let main = PaneChecks(window: window, host: host)
    window.setContentSize(NSSize(width: 800, height: 500))
    expect(main.id("open") != nil, "missing link")
    main.press("open")
    expect(main.id("study") != nil, main.report)
    let other = NSWindow(contentViewController: NSHostingController(rootView: StudySplit()))
    other.styleMask.insert(.fullSizeContentView)
    other.title = "Study"
    other.toolbar = NSToolbar(identifier: "Study")
    other.toolbar?.displayMode = .iconOnly
    other.toolbar?.insertItem(withItemIdentifier: .toggleSidebar, at: 0)
    other.toolbar?.insertItem(withItemIdentifier: .sidebarTrackingSeparator, at: 1)
    if let screen = window.screen {
      window.setFrameOrigin(NSPoint(x: screen.visibleFrame.minX, y: window.frame.minY))
    }
    other.setFrame(window.frame.offsetBy(dx: window.frame.width, dy: 0), display: true)
    other.orderFrontRegardless()

    func first<T: NSView>(_ root: NSView, _ type: T.Type, _ test: (T) -> Bool = { _ in true }) -> T?
    {
      if let view = root as? T, test(view) { return view }
      for child in root.subviews {
        if let found = first(child, type, test) { return found }
      }
      return nil
    }
    func sidebar(_ window: NSWindow) -> NSSplitViewItem? {
      window.layoutIfNeeded()
      let split = first(window.contentView!, NSSplitView.self)
      return (split?.delegate as? NSSplitViewController)?.splitViewItems.first
    }
    func glass(_ side: NSSplitViewItem) -> NSGlassEffectView? {
      sequence(first: side.viewController.view, next: \.superview)
        .compactMap { $0 as? NSGlassEffectView }.first
    }
    func box(_ v: NSView) -> NSRect { v.convert(v.bounds, to: nil) }
    func selection(_ w: NSWindow) -> NSRect? {
      first(w.contentView!, NSVisualEffectView.self) { $0.material == .selection }.map(box)
    }
    expect(sidebar(window) != nil && sidebar(other) != nil, "missing split")
    let actual = sidebar(window)!
    let reference = sidebar(other)!
    func matches() -> Bool {
      window.layoutIfNeeded()
      other.layoutIfNeeded()
      guard let pane = glass(actual), let sample = glass(reference), let row = selection(other)
      else { return false }
      return actual.behavior == .sidebar && !actual.isCollapsed && !reference.isCollapsed
        && !pane.isHiddenOrHasHiddenAncestor && !sample.isHiddenOrHasHiddenAncestor
        && box(pane) == box(sample) && box(pane).height == window.frame.height
        && pane.style == sample.style && pane.cornerRadius == sample.cornerRadius
        && NSEdgeInsetsEqual(pane.safeAreaInsets, sample.safeAreaInsets)
        && selection(window) == row && main.view("open").map(box) == row
        && first(host, NSVisualEffectView.self) { $0.material == .sidebar } == nil
    }
    func report() -> String {
      [window, other].map { w in
        let pane = sidebar(w).flatMap(glass)
        let bounds = pane.map(box) ?? .zero
        return "window \(w.frame), sidebar \(bounds), inset \(pane?.safeAreaInsets.top ?? 0), "
          + "selection \(selection(w) ?? .zero)"
      }.joined(separator: " / ")
    }
    // Exercise both callbacks even when the test process starts in the background.
    window.makeKeyAndOrderFront(nil)
    if !window.isKeyWindow { window.becomeKey() }
    expect(host.isWindowKey && matches(), report())
    let size = UserDefaults.standard.integer(forKey: "NSTableViewDefaultSizeMode")
    let heights: [Int: CGFloat] = [1: 25, 2: 32, 3: 40]
    expect(selection(other)?.height == heights[size], "size \(size) " + report())
    let count = first(host, SceneTextView.self) { $0.label?.text == "42" }
    expect(count != nil, "missing count")
    let badge = box(count!)
    let title = box(main.view("title")!)
    let symbol = box(main.view("folder")!)
    let link = box(main.view("open")!)
    expect(
      symbol.maxX <= title.minX && title.maxX <= badge.minX && badge.maxX <= link.maxX
        && abs(badge.midY - link.midY) <= 1 && abs(title.midY - link.midY) <= 1
        && abs(symbol.midY - link.midY) <= 1,
      "symbol \(symbol), title \(title), badge \(badge) in \(link)")
    other.makeKeyAndOrderFront(nil)
    if !other.isKeyWindow { window.resignKey() }
    expect(!host.isWindowKey && matches(), report())
    host.toggleSidebar(nil)
    reference.isCollapsed = true
    expect(
      actual.isCollapsed && reference.isCollapsed
        && glass(actual)?.isHiddenOrHasHiddenAncestor != false
        && glass(reference)?.isHiddenOrHasHiddenAncestor != false
        && main.span("study")?.first == 0 && main.span("open") == nil
        && selection(window) == nil, report())
    host.toggleSidebar(nil)
    reference.isCollapsed = false
    expect(matches(), report())
    func painted(gradient: Bool) -> Bool {
      window.layoutIfNeeded()
      window.displayIfNeeded()
      guard
        let entry = host.snapshot?.entries.first(where: {
          $0.column == 0 && host.routeRoots.visible.contains($0.node)
        }), let page = host.views[entry.node] as? SceneBoxView, let pane = glass(actual)
      else { return false }
      let visible =
        gradient
        ? NativeGradient.current(page)?.layer.superlayer != nil
        : macCGColorMatchesRGBA(page.paintSurface.layer?.backgroundColor, 0x1234_56ff)
      return visible && box(pane).minY == window.contentLayoutRect.maxY
        && first(host, NSVisualEffectView.self) { $0.material == .sidebar } == nil
    }
    main.press("paint")
    expect(painted(gradient: false), report())
    expect(host.performNavigationBack(), "Back was refused")
    expect(matches(), report())
    main.press("art")
    expect(painted(gradient: true), "gradient " + report())
    main.press("library")
    expect(matches(), report())
    func zoomed(_ factor: CGFloat) -> Bool {
      window.layoutIfNeeded()
      guard host.pageZoom.factor == factor, let pane = glass(actual) else { return false }
      return box(pane) == NSRect(x: 0, y: 0, width: 320 * factor, height: window.frame.height)
        && first(host, NSVisualEffectView.self) { $0.material == .sidebar } == nil
    }
    for (name, factor) in [("larger", 1.1), ("smaller", 0.9), ("reset", 1.0)] {
      main.press(name)
      expect(zoomed(factor), "zoom \(factor) \(report())")
    }
    expect(matches(), report())
    exit(0)
  }
}
