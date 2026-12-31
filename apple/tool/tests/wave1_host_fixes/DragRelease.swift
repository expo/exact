import UIKit

private final class CancelledPan: UIPanGestureRecognizer {
  override var state: UIGestureRecognizer.State {
    get { .cancelled }
    set {}
  }
}

private final class PageKey: UIKey {
  override var keyCode: UIKeyboardHIDUsage { .keyboardPageDown }
}
private final class PagePress: UIPress {
  let page = PageKey()
  var gestures: [UIGestureRecognizer] = []
  override var key: UIKey? { page }
  override var gestureRecognizers: [UIGestureRecognizer]? { gestures }
}
private final class IndirectPan: UIPanGestureRecognizer {
  override var state: UIGestureRecognizer.State {
    get { .began }
    set {}
  }
}

private final class Probe: DragScroll {
  var starts = 0
  var wheel: UIPanGestureRecognizer?

  var releases: [[Double]] = []
  var simulatedDrag = false
  override var isDragging: Bool { simulatedDrag }
  var accepts = true
  var cancelled = false
  private let pan = CancelledPan()
  override var panGestureRecognizer: UIPanGestureRecognizer {
    cancelled ? pan : wheel ?? super.panGestureRecognizer
  }
}

struct ExactSceneScrollExtent {
  let scroll_events: UInt32 = 1
}
enum Row { case scrollextent }
extension Snapshot {
  func row(_ id: UInt32, _ row: Row) -> ExactSceneScrollExtent? { ExactSceneScrollExtent() }
  struct Input {
    let target: ExactSceneTarget
  }
  func nativeTarget(_ id: UInt32) -> Input? {
    node(id).map {
      Input(
        target: ExactSceneTarget(revision: header.revision, node: id, generation: $0.generation))
    }
  }
}

enum Event { case scrolldragstart, scrolldragend }
extension SessionView {
  @discardableResult func nativeInput(
    _ input: Snapshot.Input, _ event: Event, value: String = ""
  ) -> Bool {
    let view = views[input.target.node] as! Probe
    if event == .scrolldragstart {
      view.starts += 1
      return view.accepts
    }
    view.releases.append(value.split(separator: ",").map { Double($0)! })
    return true
  }
}

@main struct DragRelease {
  @MainActor static func main() {
    let host = SessionView()
    let scroll = Probe(frame: CGRect(x: 0, y: 0, width: 100, height: 100))
    scroll.tag = 1
    host.views[1] = scroll
    scroll.contentSize = CGSize(width: 100, height: 500)
    scroll.contentInset.top = 20
    func start() {
      host.scrollViewWillBeginDragging(scroll)
      projectScrollDrag(host, scroll, CGPoint(x: 0, y: 1.5), CGPoint(x: 0, y: 600))
    }
    func move(_ y: CGFloat) {
      scroll.contentOffset.y = y
      host.enqueueScroll(scroll, allowQuiet: false, interactive: true)
    }
    scroll.contentOffset.y = 20
    start()
    move(40)
    scroll.cancelled = true
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(scroll.releases == [[0, 0, 0, 60, 0]])
    precondition(host.reports.moved[1] == nil && host.ends.isEmpty)

    scroll.cancelled = false
    start()
    host.scrollViewDidEndDragging(scroll, willDecelerate: true)
    precondition(scroll.releases.last == [0, 1.5, 0, 420, 1])
    start()
    scroll.drag = ScrollDrag(node: 1, generation: 2)
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(scroll.releases.count == 2)

    start()
    move(-40)
    scroll.cancelled = true
    host.scrollViewDidEndDragging(scroll, willDecelerate: true)
    move(-20)
    host.scrollViewDidEndDecelerating(scroll)
    host.flushReports()
    precondition(scroll.releases.last == [0, 0, 0, 0, 0] && host.ends.isEmpty)
    scroll.cancelled = false
    start()
    move(10)
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(scroll.releases.last == [0, 1.5, 0, 30, 0] && host.ends.count == 1)

    scroll.accepts = false
    start()
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(scroll.releases.count == 4)
    scroll.accepts = true
    start()
    host.resetRecycledScroll(1, scroll)
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(scroll.releases.count == 4)

    // Node 3 listens for release alone. Compare a pure bounce with travel back to the edge.
    host.views[1] = nil
    host.views[3] = scroll
    scroll.tag = 3
    scroll.contentOffset.y = -20
    for travelled in [false, true] {
      start()
      if travelled { move(30) }
      move(-50)
      projectScrollDrag(host, scroll, .zero, CGPoint(x: 0, y: -20))
      host.scrollViewDidEndDragging(scroll, willDecelerate: true)
      precondition(scroll.releases.last == [0, 0, 0, 0, travelled ? 1 : 0])
      move(-20)
      host.scrollViewDidEndDecelerating(scroll)
    }
    precondition(scroll.releases.count == 6 && host.ends.count == 1)
    scroll.tag = 1
    host.views[1] = scroll
    scroll.simulatedDrag = true
    host.reports.applying = true
    let origin = scroll.contentOffset
    scroll.setContentOffset(CGPoint(x: 0, y: 80), animated: false)
    host.scrollViewDidScroll(scroll)
    reportDirectOffset(host, scroll, origin)
    host.reports.applying = false
    host.flushReports()
    precondition(host.ends.count == 2 && host.ends.last == 100 && host.reports.moved[1] == nil)
    scroll.simulatedDrag = false
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(host.ends.count == 2)
    indirectInput()
    print("drag releases passed")
  }

  @MainActor static func indirectInput() {
    let host = SessionView()
    let scroll = Probe(frame: CGRect(x: 0, y: 0, width: 100, height: 100))
    scroll.tag = 1
    host.views[1] = scroll
    scroll.contentSize = CGSize(width: 100, height: 500)
    scroll.delegate = host
    let key = PagePress()
    let recognized = IndirectPan()
    scroll.addGestureRecognizer(recognized)
    scroll.pressesBegan([key], with: nil)
    scroll.scrollRectToVisible(CGRect(x: 0, y: 480, width: 100, height: 20), animated: false)
    scroll.pressesEnded([key], with: nil)
    key.gestures = [recognized]
    scroll.pressesBegan([key], with: nil)
    precondition(scroll.contentOffset.y == 400)
    scroll.contentOffset.y = 410
    scroll.contentOffset.y = 400
    scroll.pressesEnded([key], with: nil)
    scroll.pressesBegan([key], with: nil)
    scroll.bounds.size.height = 200
    host.reports.applying = true
    scroll.setContentOffset(CGPoint(x: 0, y: 100), animated: false)
    host.reports.applying = false
    host.scrollViewDidScroll(scroll)
    scroll.pressesEnded([key], with: nil)
    precondition(scroll.starts == 0 && scroll.releases.isEmpty)
    scroll.pressesBegan([key], with: nil)
    scroll.contentOffset.y = 120
    scroll.contentOffset.y = 160
    precondition(scroll.starts == 1 && scroll.releases.isEmpty, "keyboard takeover")
    scroll.pressesEnded([key], with: nil)
    precondition(scroll.releases == [[0, 0, 0, 160, 0]])

    scroll.contentOffset.y = 0
    scroll.wheel = IndirectPan()
    host.scrollViewWillBeginDragging(scroll)
    scroll.contentOffset.y = -10
    host.scrollViewDidEndDragging(scroll, willDecelerate: true)
    scroll.contentOffset.y = 0
    precondition(scroll.starts == 1 && scroll.releases.count == 1)
    host.scrollViewWillBeginDragging(scroll)
    precondition(scroll.starts == 1)
    scroll.contentOffset.y = 200
    scroll.contentOffset.y = 210
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(scroll.starts == 2 && scroll.releases.count == 2)
    scroll.pressesBegan([key], with: nil)
    scroll.contentOffset.y = 240
    host.scrollViewWillBeginDragging(scroll)
    scroll.pressesEnded([key], with: nil)
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(scroll.starts == 3 && scroll.releases.count == 3)
    precondition(scroll.releases.last == [0, 0, 0, 240, 0])

    scroll.pressesBegan([key], with: nil)
    host.resetRecycledScroll(1, scroll)
    scroll.contentOffset.y = 50
    scroll.pressesEnded([key], with: nil)
    precondition(scroll.starts == 3 && scroll.releases.count == 3)
  }
}
