import UIKit

private final class CancelledPan: UIPanGestureRecognizer {
  override var state: UIGestureRecognizer.State {
    get { .cancelled }
    set {}
  }
}

private final class Probe: DragScroll {
  var releases: [[Double]] = []
  var cancelled = false
  private let pan = CancelledPan()
  override var panGestureRecognizer: UIPanGestureRecognizer {
    cancelled ? pan : super.panGestureRecognizer
  }
}

extension Snapshot {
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

enum Event { case scrolldragend }
extension SessionView {
  func nativeInput(_ input: Snapshot.Input, _ event: Event, value: String) {
    let view = views[input.target.node] as! Probe
    view.releases.append(value.split(separator: ",").map { Double($0)! })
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
    scroll.contentOffset.y = 40
    func start() {
      scroll.drag = ScrollDrag(node: 1, generation: 1)
      projectScrollDrag(host, scroll, CGPoint(x: 0, y: 1.5), CGPoint(x: 0, y: 600))
    }
    start()
    scroll.cancelled = true
    host.reports.moved[1] = 1
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(scroll.releases == [[0, 0, 0, 60, 0]])
    precondition(host.reports.moved[1] == nil && host.ends.isEmpty)

    scroll.cancelled = false
    start()
    host.scrollViewDidEndDragging(scroll, willDecelerate: true)
    precondition(scroll.releases.last == [0, 1.5, 0, 420, 1])
    scroll.drag = ScrollDrag(node: 1, generation: 2)
    host.scrollViewDidEndDragging(scroll, willDecelerate: false)
    precondition(scroll.releases.count == 2)
    print("drag releases passed")
  }
}
