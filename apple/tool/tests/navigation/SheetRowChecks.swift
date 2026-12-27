import UIKit

final class PlatformBox: UIView {}

struct Snapshot {
  func childCount(_ id: UInt32) -> Int { 0 }
}

final class SessionView: UIView {
  @MainActor struct Modals { var navigation = [1: UIViewController()] }
  var modals = Modals()
  let snapshot: Snapshot? = Snapshot()
  var views: [UInt32: UIView] = [:]
  let box = PlatformBox()
  func independentPaint(_ id: UInt32) -> CALayer? { nil }
  func placement(_ id: UInt32) -> (UIView, CGRect)? { (box, .zero) }
}

@main
struct SheetRowChecks {
  @MainActor static func main() {
    let window = UIWindow()
    let host = SessionView()
    let scroll = UIScrollView()
    window.addSubview(scroll)
    scroll.addSubview(host.box)
    host.box.frame = CGRect(x: 0, y: 0, width: 200, height: 2000)
    let ids = Array(UInt32(1)...40)
    for id in ids {
      host.views[id] = PlatformBox(frame: CGRect(x: 0, y: Int(id) * 40, width: 200, height: 40))
    }
    precondition(prepareSheetRows(host, ids, [], Set(ids)).isEmpty)
    host.modals.navigation[1]?.view = scroll
    let groups = prepareSheetRows(host, ids, [], Set(ids))
    precondition(groups.count == 1)
    let group = groups[0]
    host.box.addSubview(group)
    precondition(group.hitTest(CGPoint(x: 50, y: 810), with: nil) === host.views[20])
    precondition(group.hitTest(CGPoint(x: 50, y: 10), with: nil) == nil)
    for id in ids {
      precondition(sheetRowGroup(host.views[id]!, in: host.box) === group)
    }
    var changed = ids
    changed.swapAt(1, 2)
    _ = prepareSheetRows(host, changed, Set(ids), [])
    precondition(sheetRowGroup(host.views[1]!, in: host.box) == nil)
    for id in ids { host.box.addSubview(host.views[id]!) }
    precondition(group.superview == nil && host.box.subviews.count == ids.count)
  }
}
