extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("Missing goal window") }
    let deadline = Date().addingTimeInterval(15)
    for count in [6, 0, 10] {
      if count != 6 {
        let name = count == 0 ? "Empty" : "Full"
        guard let id = host.views.keys.first(where: { host.snapshot?.name($0) == name }),
          host.performAccessiblePress(id)
        else { fatalError("Missing button \(name)") }
      }
      while true {
        window.layoutIfNeeded()
        let containers = host.views.values.compactMap { $0 as? SceneNativeViewContainer }
        if containers.count == 1, let face = containers[0].subviews.first,
          face.accessibilityValue() as? Int == count
        {
          precondition(face.window === window && !face.isHiddenOrHasHiddenAncestor)
          precondition(face.bounds.size == CGSize(width: 64, height: 64))
          precondition(!containers[0].isAccessibilityElement() && face.isAccessibilityElement())
          precondition(face.accessibilityLabel() == "Daily goal")
          break
        }
        if Date() > deadline { fatalError("Expected mounted goal at \(count)") }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
  }
}
