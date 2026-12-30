import UIKit

extension TextAreaProbeMain {
  static func checkScrolling(_ host: SessionView, _ s: Snapshot, _ area: GrowingTextArea) {
    checkCaret(host)
    s.hints[2]!.content_sizing = 1
    area.setNeedsLayout()
    area.layoutIfNeeded()
    check(
      !area.isScrollEnabled && !area.alwaysBounceVertical,
      "a fitting composer must leave scrolling to its parent")
    var row = ExactSceneScrollExtent()
    row.node = 2
    row.keyboard_dismissal = 2
    func apply(_ value: ExactSceneScrollExtent?) {
      s.extent = value
      host.fieldFace(2)
      area.layoutIfNeeded()
    }
    apply(row)
    check(
      area.keyboardDismissMode == .interactive && area.alwaysBounceVertical && area.isScrollEnabled,
      "short textarea must accept a dismissal drag")
    apply(nil)
    check(
      area.keyboardDismissMode == .none && !area.alwaysBounceVertical && !area.isScrollEnabled,
      "removing dismissal must restore a fitting composer")
    area.text = Array(repeating: "line", count: 14).joined(separator: "\n")
    area.setNeedsLayout()
    area.layoutIfNeeded()
    check(area.isScrollEnabled, "an overflowing composer must scroll to keep its caret visible")
    area.contentOffset.y = 24
    area.text = ""
    area.setNeedsLayout()
    area.layoutIfNeeded()
    check(
      !area.isScrollEnabled && area.contentOffset == .zero,
      "a cleared composer must return to its origin")
    s.hints[2]!.content_sizing = 0
    area.setNeedsLayout()
    area.layoutIfNeeded()
    check(area.isScrollEnabled, "a fixed textarea keeps native scrolling")

    apply(row)
    check(
      area.keyboardDismissMode == .interactive && area.alwaysBounceVertical,
      "fixed textarea missed its dismissal mode")
    area.textInputResetRecycled()
    check(
      area.keyboardDismissMode == .none && !area.alwaysBounceVertical && area.isScrollEnabled,
      "recycled textarea kept its dismissal mode")
    apply(nil)
  }

  private static func checkCaret(_ parent: SessionView) {
    let host = SessionView(frame: parent.bounds)
    parent.addSubview(host)
    defer { host.removeFromSuperview() }
    host.listenEdits = false
    let area = GrowingTextArea(frame: CGRect(x: 16, y: 16, width: 300, height: 120))
    area.tag = 2
    host.views[2] = area
    host.addSubview(area)
    host.installTextArea(area)
    host.snapshot!.nodes[2] = parent.snapshot!.nodes[2]
    host.snapshot!.hints[2]!.content_sizing = 1
    area.contentInsetAdjustmentBehavior = .never
    area.font = .systemFont(ofSize: 18)
    area.textContainerInset = UIEdgeInsets(top: 9, left: 12, bottom: 9, right: 12)
    area.layoutIfNeeded()
    check(area.becomeFirstResponder(), "composer failed to focus")
    func checkVisible() {
      area.layoutIfNeeded()
      let caret = area.caretRect(for: area.selectedTextRange!.end)
      let visible = area.bounds.inset(by: area.adjustedContentInset)
      check(
        caret.minY >= visible.minY && caret.maxY <= visible.maxY,
        "caret \(caret) outside composer \(visible)")
    }
    for _ in 1...8 {
      area.insertText("line\n")
      check(area.text.hasSuffix("\n"), "composer rejected Return")
      checkVisible()
    }
    area.contentOffset.y = 0
    area.setNeedsLayout()
    area.layoutIfNeeded()
    check(area.contentOffset.y == 0, "layout interrupted reading")
    area.text = "one\ntwo\nthree\nfour"
    area.layoutIfNeeded()
    check(!area.isScrollEnabled, "four lines should fit before insets")
    area.contentInset = UIEdgeInsets(top: 8, left: 0, bottom: 40, right: 0)
    area.layoutIfNeeded()
    check(area.isScrollEnabled, "insets clipped a fitting composer")
    area.text += "!"
    area.selectedRange = NSRange(location: area.text.utf16.count, length: 0)
    checkVisible()
    area.resignFirstResponder()
    area.textInputResetRecycled()
    area.contentOffset.y = -80
    area.setNeedsLayout()
    area.layoutIfNeeded()
    check(area.contentOffset.y == -8, "recycled composer kept an invalid offset")
    area.text = ""
    area.layoutIfNeeded()
    check(!area.isScrollEnabled && area.contentOffset.y == -8, "wrong inset origin")
  }
}
