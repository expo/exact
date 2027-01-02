import UIKit

final class SearchWindow: UIWindow { override var isKeyWindow: Bool { true } }

@main final class SessionView: UIView, UITextFieldDelegate {
  var views: [UInt32: UIView] = [:]
  var queries: [String] = []
  var editable = true
  var allowReturn = false

  func textFieldShouldReturn(_ field: UITextField) -> Bool { allowReturn }

  func textInputPermitsEdit(_ field: UITextField, replacing: (NSRange, String)? = nil) -> Bool {
    editable
  }
  func textInputDidBegin(_ field: UITextField) {}
  func textInputDidEnd(_ field: UITextField) {}
  func edit(_ field: UITextField) { queries.append(field.text!) }

  static func main() {
    let window = SearchWindow(frame: CGRect(x: 0, y: 0, width: 1024, height: 768))
    window.isHidden = false
    let host = SessionView(frame: window.bounds)
    window.addSubview(host)
    let list = UIScrollView(frame: host.bounds)
    host.addSubview(list)
    var hints = ExactSceneFieldHints()
    hints.editor_events = 1 << 18
    func mount() -> ListSearch {
      let header = listSearchType(host, hints)!.init() as! ListSearch
      let field = listSearchEditor(host, header, 1) as! UISearchTextField
      host.views[1] = field
      list.addSubview(listSearchContainer(host, field))
      precondition(header.superview === list)
      header.frame = CGRect(x: 0, y: 0, width: 1024, height: 56)
      header.layoutIfNeeded()
      return header
    }
    let header = mount()
    let bar = header.bar
    let field = bar.searchTextField
    let wide = bar.directionalLayoutMargins.leading
    precondition(wide == header.readableContentGuide.layoutFrame.minX)
    precondition(field.becomeFirstResponder())
    // A probe has no UIApplication to dispatch the bar’s editing events.
    header.searchBarTextDidBeginEditing(bar)
    if header.traitCollection.userInterfaceIdiom == .pad {
      precondition(header.subviews.contains { $0 is UIToolbar })
    } else {
      precondition(bar.showsCancelButton)
    }
    field.setMarkedText("にほん", selectedRange: NSRange(location: 3, length: 0))
    header.searchBar(bar, textDidChange: "にほん")
    header.frame.size.width = 360
    header.layoutIfNeeded()
    precondition(bar.directionalLayoutMargins.leading < wide)
    precondition(field.markedTextRange != nil && host.queries.isEmpty)
    field.unmarkText()
    let limit = Date(timeIntervalSinceNow: 3)
    while host.queries.isEmpty && Date() < limit {
      RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
    }
    precondition(host.queries == ["にほん"])
    field.setMarkedText("語", selectedRange: NSRange(location: 1, length: 0))
    header.searchBar(bar, textDidChange: "にほん語")
    header.searchBarCancelButtonClicked(bar)
    precondition(host.queries == ["にほん", ""] && field.text == "")
    header.searchBarTextDidEndEditing(bar)
    precondition(!field.isFirstResponder && !bar.showsCancelButton)
    list.contentOffset.y = 100
    precondition(header.convert(header.bounds, to: host).maxY < 0)
    header.searchBarTextDidBeginEditing(bar)
    host.editable = false
    bar.text = "locked"
    precondition(!header.searchBarShouldBeginEditing(bar))
    header.searchBarCancelButtonClicked(bar)
    precondition(field.text == "locked" && host.queries.count == 2)
    host.editable = true
    precondition(field.becomeFirstResponder())
    header.searchBarTextDidBeginEditing(bar)
    header.searchBarSearchButtonClicked(bar)
    precondition(field.isFirstResponder)
    host.allowReturn = true
    header.searchBarSearchButtonClicked(bar)
    precondition(!field.isFirstResponder)
    header.removeFromSuperview()
    let next = mount()
    header.searchBar(bar, textDidChange: "late")
    precondition(host.queries.count == 2 && !next.bar.showsCancelButton)
  }
}
