extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard #available(macOS 26, *) else { return }
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, let snapshot = host.snapshot else {
      fatalError("missing window")
    }
    func view(_ name: String) -> NSView {
      guard let id = host.testIds.first(where: { $0.value == name })?.key,
        let view = mountedMacView(host, id)
      else { fatalError("missing \(name)") }
      return view
    }
    func glass(_ box: NSView) -> NSGlassEffectView {
      box.subviews.first!.subviews.first as! NSGlassEffectView
    }
    var failures: [String] = []
    func check(_ ok: Bool, _ message: String) {
      if !ok { failures.append(message) }
    }
    let group = view("group") as! SceneBoxView
    let first = view("first") as! SceneBoxView
    let second = view("second") as! SceneBoxView
    let save = view("save") as! SceneControlView
    let face = save.face!
    let label = view("label")
    let button = view("action")
    let clipped = label.superview
    let tint = glass(save).tintColor
    for step in 0...2 {
      window.layoutIfNeeded()
      check(face.cell.title == "Save" && face.cell.image != nil, "caption and symbol")
      check(face.superview === glass(save).contentView, "native face at step \(step)")
      if step == 1 { check(glass(save).tintColor != tint, "accent change") }
      check(
        label.superview === clipped && label.isDescendant(of: first) && clipped?.layer?.mask != nil,
        "border clip")
      if step == 1 {
        check(button.superview === second, "blur")
      } else {
        check(
          label.superview === glass(first).contentView
            && label.superview?.frame.size == first.bounds.size, "label")
        check(
          button.superview === glass(second).contentView
            && button.superview?.frame.size == second.bounds.size, "button")
      }
      let center = NSPoint(x: button.bounds.midX, y: button.bounds.midY)
      check(host.contentHit(at: button.convert(center, to: nil)) === button, "button hit")
      if step < 2 { precondition(button.accessibilityPerformPress()) }
    }
    let size = second.bounds.size
    let buttonSize = button.frame.size
    second.setFrameSize(NSSize(width: size.width / 2, height: size.height / 2))
    second.setBoundsSize(size)
    window.layoutIfNeeded()
    let content = glass(second).contentView!
    check(
      content.convert(content.bounds, to: second) == second.bounds
        && content.frame.size == size && button.frame.size == buttonSize
        && glass(second).frame.size == size, "scaled content")
    second.setFrameSize(size)
    second.setBoundsSize(size)
    window.layoutIfNeeded()
    check(content.frame.size == size && button.frame.size == buttonSize, "restored size")
    removeAppMaterialFromBox(group)
    check(button.superview === second && face.superview === save, "leaving group")
    applyAppMaterialOnBox(group, group.nodeId, snapshot, host, closed: false)
    check(
      button.superview === glass(second).contentView && face.superview === glass(save).contentView,
      "joining group")
    let cached = glass(first)
    removeAppMaterialFromBox(first, savingFor: host)
    check(label.isDescendant(of: first) && label.superview?.layer?.mask != nil, "detached clip")
    removeAppMaterialFromBox(second)
    check(button.superview === second, "detached button")
    applyAppMaterialOnBox(second, second.nodeId, snapshot, host, closed: false)
    check(
      glass(second) === cached && button.superview === cached.contentView
        && !label.isDescendant(of: cached), "cached effect")
    if !failures.isEmpty { fatalError(failures.joined(separator: ", ")) }
  }
}
