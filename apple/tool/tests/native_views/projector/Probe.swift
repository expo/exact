extension Anchor {
  private func probe() {
    Task { @MainActor in
      guard let scene = window?.windowScene else { return }
      precondition(controller?.view.window?.windowScene === scene && registration != nil)
      let app = UIApplication.shared
      let others = app.connectedScenes.compactMap { $0 as? UIWindowScene }.filter {
        $0 !== scene && $0.session.role == .windowApplication
      }
      guard let other = others.first else {
        app.activateSceneSession(for: .init()) { error in fatalError(error.localizedDescription) }
        return
      }
      let first = other.windows.flatMap(descendants).compactMap { $0 as? Anchor }.first!
      precondition(first.controller?.view.window?.windowScene === other)
      let parallel = first.feed.connect()
      check(parallel, "Two plus three?", "")
      signal("connect")
      let original = await projection()
      check(original, "Two plus three?", "")
      feed.latest = .init(question: "Two plus three?", answer: "Five")
      check(original, "Two plus three?", "Five")
      check(parallel, "Two plus three?", "")
      signal("disconnect")
      while original.view.window != nil || external != nil { await tick() }
      check(original, nil, nil)
      feed.latest = .init(question: "Three plus four?", answer: "")
      signal("reconnect")
      let resumed = await projection()
      check(resumed, "Three plus four?", "")
      retire()
      precondition(registration == nil)
      check(resumed, nil, nil)
      check(parallel, "Two plus three?", "")
      signal("result")
    }
  }

  private func signal(_ name: String) {
    try! "visible".write(
      to: URL.documentsDirectory.appending(path: name), atomically: true, encoding: .utf8)
  }

  private func tick() async {
    try! await Task.sleep(for: .milliseconds(60))
  }

  private var external: UIScene? {
    UIApplication.shared.connectedScenes.first {
      $0.session.role == .windowExternalDisplayNonInteractive
    }
  }

  private func projection() async -> Slide {
    while external == nil { await tick() }
    let delegate = external!.delegate as! ProjectorScene
    let window = delegate.window!
    precondition(!window.isUserInteractionEnabled)
    return window.rootViewController as! Slide
  }

  private func descendants(_ root: UIView) -> [UIView] {
    [root] + root.subviews.flatMap(descendants)
  }

  private func check(_ slide: Slide, _ question: String?, _ answer: String?) {
    let views = descendants(slide.view)
    precondition(!slide.view.isUserInteractionEnabled && !views.contains { $0 is UIControl })
    let labels = views.compactMap { $0 as? UILabel }
    precondition(labels.map { $0.text } == [question, answer])
    precondition(labels[1].isHidden == (answer?.isEmpty != false))
  }
}
