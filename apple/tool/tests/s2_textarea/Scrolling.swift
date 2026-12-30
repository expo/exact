import UIKit

extension TextAreaProbeMain {
  static func checkScrolling(_ host: SessionView, _ s: Snapshot, _ area: GrowingTextArea) {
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

  static func checkCaret(_ parent: SessionView) {
    let host = SessionView(frame: parent.bounds)
    parent.addSubview(host)
    defer { host.removeFromSuperview() }
    let scene = host.snapshot!
    final class Composer: GrowingTextArea {
      var rounding: CGFloat = 0
      override func sizeThatFits(_ size: CGSize) -> CGSize {
        var result = super.sizeThatFits(size)
        result.height -= rounding
        return result
      }
    }
    let area = Composer(frame: CGRect(x: 16, y: 16, width: 300, height: 120))
    area.tag = 2
    host.views[2] = area
    host.addSubview(area)
    host.installTextArea(area)
    scene.nodes[2] = ExactSceneNode(
      node: 2, generation: 5,
      flags: SceneFlag.editable | SceneFlag.fieldMultiline | SceneFlag.fieldPolicy
        | SceneFlag.fieldComputed | SceneFlag.fieldInput)
    scene.hints[2]!.content_sizing = 1
    area.contentInsetAdjustmentBehavior = .never
    scene.fonts[2] = 18
    scene.insets[2] = .init(node: 2, top: 9, right: 12, bottom: 9, left: 12)
    scene.texts[2] = ""
    host.fieldFace(2)
    area.layoutIfNeeded()
    check(area.becomeFirstResponder(), "composer failed to focus")
    func checkVisible() {
      area.layoutIfNeeded()
      let caret = area.caretRect(for: area.selectedTextRange!.end)
      let visible = area.bounds.inset(by: area.adjustedContentInset)
      check(
        caret.minY >= visible.minY && caret.maxY <= visible.maxY,
        "caret outside composer")
    }
    func reply() {
      scene.header.revision += 1
      scene.texts[2] = host.posts.last?.1
      host.fieldFace(2)
      host.settleFields()
      area.frame.size.height = min(120, area.sizeThatFits(CGSize(width: 300, height: 1000)).height)
      area.layoutIfNeeded()
    }
    area.frame.size.height = 40
    area.layoutIfNeeded()
    host.reply = reply
    for _ in 1...4 {
      area.insertText("line\n")
      check(host.posts.last?.1 == area.text, "composer missed Return")
      checkVisible()
    }
    host.reply = nil
    check(area.bounds.height == 120 && area.isScrollEnabled, "composer missed cap")
    check(host.animated || UIAccessibility.isReduceMotionEnabled, "cap lost animation")
    area.contentInset.bottom = 32
    checkVisible()
    host.postedRuns = 1
    area.insertText("line\n")
    check(!host.immediate, "busy composer answered inline")
    area.layoutIfNeeded()
    host.postedRuns = 0
    area.contentInset.bottom = 60
    reply()
    checkVisible()
    area.contentInset = .zero
    area.layoutIfNeeded()
    area.contentOffset.y = 0
    area.setNeedsLayout()
    area.layoutIfNeeded()
    check(area.contentOffset.y == 0, "layout interrupted reading")
    host.writeTextInput(2, area, "prefix\n" + area.text, from: area.text, source: .assignment)
    area.layoutIfNeeded()
    check(area.contentOffset.y == 0, "assignment interrupted reading")
    area.insertText("!")
    checkVisible()
    area.selectedRange = NSRange(location: area.text.utf16.count - 2, length: 0)
    let old = area.text!
    let prefix = "more\nlines\n"
    host.writeTextInput(2, area, prefix + old, from: old, source: .assignment)
    check(area.selectedRange.location == (prefix + old).utf16.count - 2, "lost restored selection")
    checkVisible()
    host.listenEdits = false
    area.text = "one\ntwo\nthree\nfour"
    area.layoutIfNeeded()
    check(!area.isScrollEnabled, "four lines should fit before insets")
    area.contentInset = UIEdgeInsets(top: 8, left: 0, bottom: 40, right: 0)
    area.layoutIfNeeded()
    check(area.isScrollEnabled, "insets clipped a fitting composer")
    area.insertText("!")
    area.selectedRange = NSRange(location: area.text.utf16.count, length: 0)
    checkVisible()
    area.rounding = 0.5
    area.contentOffset.y = 100
    area.contentInset.bottom += 1
    area.layoutIfNeeded()
    check(abs(area.contentOffset.y - (area.contentSize.height - 79)) < 0.01, "content clamp")
    area.rounding = 0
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
