import UIKit

enum SceneFlag { static let scrolls: UInt32 = 1 }

final class Snapshot {
  struct Node {
    var flags: UInt32
    var frame: CGRect
    var x: CGFloat { frame.minX }
    var y: CGFloat { frame.minY }
  }
  var height: CGFloat = 0
  func node(_ id: UInt32) -> Node? {
    Node(
      flags: id == 1 ? SceneFlag.scrolls : 0, frame: CGRect(x: 0, y: height, width: 1, height: 0))
  }
  func inert(_ id: UInt32) -> Bool { false }
  func parent(_ id: UInt32) -> Int { id == 2 ? 1 : -1 }
}

func reorderCredit(_ host: SessionView, _ id: UInt32) -> UIEdgeInsets { .zero }

@MainActor final class SessionView: NSObject, UIScrollViewDelegate {
  let snapshot: Snapshot? = Snapshot()
  var views: [UInt32: UIView] = [:]
  var ends = 0
  func scrollViewDidEndScrollingAnimation(_ scroll: UIScrollView) { ends += 1 }
}

private final class Transcript: EndRevealScroll {
  var holding = false
  var panning = false
  var coasting = false
  override var isTracking: Bool { holding }
  override var isDragging: Bool { panning }
  override var isDecelerating: Bool { coasting }
}

@main struct GrowingEnd {
  @MainActor static func main() {
    let host = SessionView()
    let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 200, height: 300))
    let scroll = Transcript(frame: window.bounds)
    window.addSubview(scroll)
    scroll.contentInsetAdjustmentBehavior = .never
    scroll.contentInset.bottom = 10
    scroll.delegate = host
    host.views[1] = scroll
    func grow(_ height: CGFloat) {
      scroll.contentSize = CGSize(width: 200, height: height)
      host.snapshot?.height = height
      host.revealElement([(46, 2)])
    }
    func frame() {
      let before = scroll.contentOffset.y
      scroll.advanceEndReveal(by: 1.0 / 60)
      let step = scroll.contentOffset.y - before
      precondition((0...8.001).contains(step), "jumped by \(step)")
    }
    grow(280)
    if UIAccessibility.isReduceMotionEnabled {
      grow(315)
      precondition(scroll.contentOffset.y == 25 && !endRevealActive(scroll))
      print("growing end passed")
      return
    }
    for line in 1...100 {
      grow(280 + CGFloat(line) * 20)
      for _ in 0..<3 { frame() }
      let lag = scroll.contentSize.height - 290 - scroll.contentOffset.y
      precondition((0...40).contains(lag), "fell behind by \(lag)")
    }
    for _ in 0..<30 { frame() }
    precondition(scroll.contentOffset.y == 1990 && host.ends == 1)

    scroll.holding = true
    grow(2300)
    frame()
    precondition(scroll.contentOffset.y == 1990)
    scroll.holding = false
    frame()
    precondition(scroll.contentOffset.y > 1990)
    scroll.panning = true
    scroll.contentOffset.y = 1800
    grow(2320)
    frame()
    scroll.panning = false
    scroll.coasting = true
    grow(2340)
    frame()
    scroll.coasting = false
    frame()
    precondition(scroll.contentOffset.y == 1800, "growth pulled the reader back")

    scroll.contentOffset.y = 2050
    scroll.panning = true
    grow(2360)
    frame()
    scroll.panning = false
    scroll.coasting = true
    grow(2380)
    frame()
    precondition(scroll.contentOffset.y == 2050)
    scroll.coasting = false
    for _ in 0..<30 { frame() }
    precondition(scroll.contentOffset.y == 2090, "lost growth during a clamped gesture")

    grow(2400)
    frame()
    host.revealElement([(30, 2)])
    precondition(scroll.contentOffset.y == 2110)
    grow(2420)
    host.revealElement([(54, 1), (55, 0), (56, Float(-30).bitPattern)])
    frame()
    precondition(scroll.contentOffset.y == 2080, "the reveal outlived scrollBy")
    scroll.contentOffset.y = 2130
    scroll.coasting = true
    grow(2440)
    frame()
    scroll.contentOffset.y = 2090
    scroll.coasting = false
    frame()
    precondition(scroll.contentOffset.y == 2090, "the reader left the edge at release")
    scroll.contentOffset.y = 2150
    grow(2460)
    frame()
    let interrupted = scroll.contentOffset
    interruptEndReveal(scroll)
    frame()
    precondition(scroll.contentOffset == interrupted && !endRevealActive(scroll))
    print("growing end passed")
  }
}
