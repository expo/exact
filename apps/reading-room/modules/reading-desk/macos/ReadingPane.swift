import AppKit
import WebKit

final class ReadingPane: NSView, NSWindowDelegate {
  private let snapshot = NSImageView()
  private var panel: NSPanel?
  private(set) var page: WKWebView?
  var floating: Bool { panel != nil }
  var showingSnapshot: Bool { snapshot.image != nil }

  let bar = ReadingBar()
  private var content: NSRect {
    NSRect(x: 0, y: 0, width: bounds.width, height: max(0, bounds.height - 72))
  }

  func select(_ next: WKWebView) {
    dock()
    showPage()
    let focus = page != nil
    page?.isHidden = true
    if bar.superview == nil { addSubview(bar) }
    attach(next)
    next.isHidden = false
    if focus { window?.makeFirstResponder(next) }
  }

  private func attach(_ page: WKWebView) {
    self.page = page
    page.frame = content
    page.autoresizingMask = [.width, .height]
    if page.superview !== self { addSubview(page) }
  }

  func show(_ image: NSImage) {
    dock()
    snapshot.image = image
    snapshot.frame = content
    snapshot.autoresizingMask = [.width, .height]
    snapshot.imageScaling = .scaleProportionallyUpOrDown
    addSubview(snapshot)
    page?.isHidden = true
  }

  func showPage() {
    if showingSnapshot {
      snapshot.removeFromSuperview()
      snapshot.image = nil
      page?.isHidden = false
    }
  }

  func togglePanel() {
    guard let page else { return }
    if floating {
      dock()
      return
    }
    showPage()
    let panel = NSPanel(
      contentRect: NSRect(x: 0, y: 0, width: 400, height: 260),
      styleMask: [.titled, .closable, .resizable, .nonactivatingPanel], backing: .buffered,
      defer: false)
    panel.title = "Reading Room"
    panel.isReleasedWhenClosed = false
    panel.level = .floating
    panel.delegate = self
    panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    self.panel = panel
    page.isHidden = false
    panel.contentView?.addSubview(page)
    page.frame = panel.contentView!.bounds
    if window?.isVisible == true {
      panel.center()
      panel.orderFront(nil)
    }
  }

  private func dock() {
    guard let panel, let page else { return }
    panel.delegate = nil
    panel.orderOut(nil)
    self.panel = nil
    attach(page)
  }

  func windowWillClose(_ notification: Notification) { dock() }

  override func layout() {
    super.layout()
    bar.frame = NSRect(x: 0, y: content.height, width: bounds.width, height: 72)
    if !floating { page?.frame = content }
    if showingSnapshot { snapshot.frame = content }
  }

  override func performKeyEquivalent(with event: NSEvent) -> Bool {
    guard let page, !page.isHidden, !floating, let responder = window?.firstResponder as? NSView,
      responder === page || responder.isDescendant(of: page),
      event.modifierFlags.intersection([.command, .control, .option, .shift]) == .command
    else { return super.performKeyEquivalent(with: event) }
    if let key = event.charactersIgnoringModifiers, bar.shortcut(key) { return true }
    return super.performKeyEquivalent(with: event)
  }

  func close() {
    dock()
    showPage()
    page = nil
    bar.send = nil
  }
}
