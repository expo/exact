import UIKit

final class SceneBox: UIView { weak var host: SessionView? }
final class SceneScroll: UIScrollView { weak var host: SessionView? }
func applyTextAreaGate(_: SessionView, _: UIView, enabled: Bool, node: ExactSceneNode) {}
extension SessionView {
  var layers: [UInt32: CALayer] { [:] }
  func isNonInteractiveTextView(_: UIView) -> Bool { false }
}

extension Runner {
  static func main() {
    let window = SearchWindow(frame: CGRect(x: 0, y: 0, width: 1024, height: 768))
    window.isHidden = false
    let toolbar = UIToolbar()
    let label = UILabel()
    label.text = "Abbrechen"
    label.font = .systemFont(ofSize: 30)
    toolbar.addSubview(label)
    check(
      labelledSearchActionWidth(toolbar, within: 320) >= label.intrinsicContentSize.width + 24,
      "clipped Cancel title")
    let host = SessionView(frame: window.bounds)
    window.addSubview(host)
    let list = UIScrollView(frame: host.bounds)
    host.addSubview(list)
    let scene = host.snapshot!
    let flags = SceneFlag.editable | SceneFlag.fieldPolicy | SceneFlag.fieldInput
    scene.nodes[1] = makeNode(1, flags: flags)
    scene.hints[1] = makeHints(1, keyboard: 7, returnkey: 4, search: 1)
    scene.hints[1]!.editor_events = (1 << 18) | 256
    func mount() -> ListSearch {
      let header = listSearchType(host, scene.hints[1]!)!.init() as! ListSearch
      let field = listSearchEditor(host, header, 1) as! UISearchTextField
      field.tag = 1
      host.views[1] = field
      list.addSubview(listSearchContainer(host, field))
      check(header.superview === list, "mount")
      header.frame = CGRect(x: 0, y: 0, width: 1024, height: 56)
      header.layoutIfNeeded()
      return header
    }
    let header = mount()
    let bar = header.bar
    let field = bar.searchTextField
    // A probe has no UIApplication to dispatch the bar's editing events.
    func focus() {
      check(field.becomeFirstResponder(), "focus")
      header.searchBarTextDidBeginEditing(bar)
    }
    func mark(_ text: String) {
      field.setMarkedText(text, selectedRange: NSRange(location: text.utf16.count, length: 0))
      header.searchBar(bar, textDidChange: field.text!)
    }
    var queries: [String] { host.postedTexts.map { $0.1 } }
    let wide = bar.directionalLayoutMargins.leading
    check(wide == header.readableContentGuide.layoutFrame.minX, "wide margin")
    focus()
    if header.traitCollection.userInterfaceIdiom == .pad {
      check(header.subviews.contains { $0 is UIToolbar }, "iPad Cancel")
    } else {
      check(bar.showsCancelButton, "phone Cancel")
    }
    mark("にほん")
    header.frame.size.width = 360
    header.layoutIfNeeded()
    check(bar.directionalLayoutMargins.leading < wide, "narrow margin")
    check(field.markedTextRange != nil && queries.isEmpty, "premature commit")
    field.unmarkText()
    wait { !queries.isEmpty }
    check(queries == ["にほん"], "missing commit")
    scene.hints[1]!.editor_events |= 10 | (1 << 16)
    mark("語")
    check(host.events == ["start", "marked にほん語"], "composition \(host.events)")
    header.searchBarCancelButtonClicked(bar)
    check(queries == ["にほん", ""] && field.text == "", "Cancel must clear once")
    header.searchBarTextDidEndEditing(bar)
    check(!host.awaitingCommit(field) && host.composingFields.isEmpty, "stale composition")
    check(host.events.suffix(2) == ["end 0 ", "cancel"], "Cancel order \(host.events)")
    check(!field.isFirstResponder && !bar.showsCancelButton, "Cancel must resign")
    list.contentOffset.y = 100
    check(header.convert(header.bounds, to: host).maxY < 0, "bar stayed visible")
    focus()
    scene.nodes[1]!.flags |= SceneFlag.fieldReadonly
    bar.text = "locked"
    check(!header.searchBarShouldBeginEditing(bar), "read-only edit")
    header.searchBarCancelButtonClicked(bar)
    check(
      !field.isFirstResponder && field.text == "locked" && host.cancels == [1, 1],
      "read-only Cancel")
    scene.nodes[1]!.flags = flags
    focus()
    field.returnKeyType = .next
    header.searchBarSearchButtonClicked(bar)
    check(field.isFirstResponder, "Next must retain focus")
    field.returnKeyType = .search
    header.searchBarSearchButtonClicked(bar)
    check(!field.isFirstResponder, "Search must resign")
    var effect = ExactSceneEffect()
    effect.interactive = 1
    scene.effects[1] = effect
    host.applyNativeAppearance(1)
    check(header.alpha == 0 && field.alpha == 1, "opacity must cover the whole bar once")
    scene.effects[1] = nil
    host.applyNativeAppearance(1)
    for disabled in [true, false] {
      focus()
      if disabled { scene.nodes[1]!.flags |= SceneFlag.disabled } else { scene.inertIds.insert(1) }
      host.applyNativeAppearance(1)
      check(!field.isFirstResponder && !header.isUserInteractionEnabled, "blocked bar")
      check(listSearchList(host, [field]).count == 1 && !bar.showsCancelButton, "stale Cancel")
      scene.nodes[1]!.flags = flags
      scene.inertIds = []
      host.applyNativeAppearance(1)
      check(header.isUserInteractionEnabled, "bar did not recover")
    }
    header.removeFromSuperview()
    let next = mount()
    header.searchBar(bar, textDidChange: "late")
    check(queries.count == 2 && !next.bar.showsCancelButton, "stale event")
  }
}
