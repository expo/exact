extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, let menus = host.menuHostStorage as? MacMenuHost,
      let status = menus.statusStorage as? MacStatusItems
    else { fatalError("missing menus") }
    window.becomeKey()
    func node(_ name: String) -> UInt32 {
      host.testIds.first { $0.value == name }!.key
    }
    func check(_ menu: NSMenu?, _ name: String) {
      guard let row = menu?.items.first, let image = row.image else {
        fatalError("\(name) has no picture in \(String(describing: menu?.items))")
      }
      guard row.accessibilityLabel() == "Mark Choose" else {
        fatalError("\(name) label \(row.accessibilityLabel() ?? "-")")
      }
      guard !image.isTemplate, image.size == NSSize(width: 18, height: 9) else {
        fatalError("\(name) image \(image)")
      }
      let rep = NSBitmapImageRep(data: image.tiffRepresentation!)!
      let center = rep.colorAt(x: rep.pixelsWide / 2, y: rep.pixelsHigh / 2)!.usingColorSpace(
        .sRGB)!
      guard center.redComponent > 0.9, center.greenComponent < 0.25, center.blueComponent < 0.1
      else { fatalError("\(name) color \(center)") }
    }
    let choices = node("choices")
    let pick = node("pick")
    let marks = node("marks")
    func checkPictures() {
      check(status.items[choices]?.menu, "status")
      check(menus.buildMenu(marks, host.snapshot!, 1, [], page: true), "page")
      check(menus.buildMenu(marks, host.snapshot!, 1, []), "context")
      check(menus.mounted[pick]?.submenu, "bar")
    }
    checkPictures()
    precondition(host.performAccessiblePress(node("toggle")))
    precondition(
      status.items[choices]?.menu?.items.first?.image?.isTemplate == true, "status symbol")
    precondition(menus.mounted[pick]?.submenu?.items.first?.image?.isTemplate == true, "bar symbol")
    precondition(host.performAccessiblePress(node("toggle")))
    checkPictures()
  }
}
