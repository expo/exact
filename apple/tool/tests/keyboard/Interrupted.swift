extension KeyboardResizeMain {
  // The first report moves the label. The second interrupts that motion and changes no place of
  // the scene, so only the keyboard host can finish it.
  static func checkInterrupted(_ page: SessionView, _ shown: CGRect) {
    let label = UIView(frame: CGRect(x: 20, y: 300, width: 100, height: 40))
    let end = CGRect(x: 20, y: 100, width: 100, height: 40)
    page.views[9] = label
    page.addSubview(label)
    CATransaction.flush()
    page.onResize = {
      guard page.places[9] == nil else { return }
      page.places[9] = end
      label.frame = end
    }
    let taller = CGRect(x: 0, y: shown.minY - 50, width: shown.width, height: shown.height + 50)
    for rect in [shown, taller] {
      postKeyboard(
        UIResponder.keyboardWillChangeFrameNotification, screenRect: rect, duration: 1, curve: 7)
      CATransaction.flush()
    }
    check(label.frame == end, "an interrupted keyboard left a view at \(label.frame)")
    check(label.layer.animationKeys() != nil, "an interrupted keyboard dropped a motion")
    postKeyboard(UIResponder.keyboardWillHideNotification, screenRect: nil)
    page.onResize = nil
    page.views[9] = nil
    label.removeFromSuperview()
  }
}
