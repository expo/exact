import UIKit

// UIKit resolves the status bar tap before it consults a scroll delegate.
// Group mounted ports by controller so a retained page keeps its own reader
// through an interactive pop, including when the gesture is cancelled.
@MainActor private final class StatusBarPorts {
  static let key = unsafeBitCast(StatusBarPorts.self, to: UnsafeRawPointer.self)
  let ports = NSHashTable<UIScrollView>.weakObjects()
  var changed = false

  static func attached(_ host: SessionView) -> StatusBarPorts? {
    objc_getAssociatedObject(host, key) as? StatusBarPorts
  }

  func select(_ ports: [UIScrollView], in page: UIViewController) {
    let named = page.contentScrollView(for: .top)
    let visible = ports.filter { port in
      var view: UIView? = port
      while let current = view, current !== page.viewIfLoaded {
        if current.isHidden || current.alpha == 0 { return false }
        view = current.superview
      }
      return view != nil && !port.bounds.isEmpty
    }
    let reader =
      visible.first { $0 === named }
      ?? visible.filter { port in
        !(port is UITextView)
          && port.contentSize.height + port.adjustedContentInset.top
            + port.adjustedContentInset.bottom > port.bounds.height
      }.max { a, b in
        if a.bounds.height != b.bounds.height { return a.bounds.height < b.bounds.height }
        return a.tag > b.tag
      } ?? visible.min { $0.tag < $1.tag }
    for port in ports {
      let eligible = port === reader
      if port.scrollsToTop != eligible { port.scrollsToTop = eligible }
    }
  }
}

@MainActor func registerStatusBarPort(_ host: SessionView, _ view: UIView) {
  guard let scroll = view as? UIScrollView, host.traitCollection.userInterfaceIdiom == .phone else {
    return
  }
  let state: StatusBarPorts
  if let existing = StatusBarPorts.attached(host) {
    state = existing
  } else {
    state = StatusBarPorts()
    objc_setAssociatedObject(host, StatusBarPorts.key, state, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  if !state.ports.contains(scroll) {
    state.ports.add(scroll)
    state.changed = true
  }
}

@MainActor func retireStatusBarPort(_ host: SessionView, _ view: UIView) {
  guard let scroll = view as? UIScrollView, let state = StatusBarPorts.attached(host) else {
    return
  }
  state.ports.remove(scroll)
  state.changed = true
  scroll.scrollsToTop = false
}

@MainActor func syncStatusBarPorts(_ host: SessionView, _ changed: @autoclosure () -> Bool) {
  guard let state = StatusBarPorts.attached(host), state.changed || changed() else { return }
  state.changed = false
  var groups: [UIViewController: [UIScrollView]] = [:]
  for port in state.ports.allObjects {
    var responder = port.next
    while let next = responder, !(next is UIViewController) { responder = next.next }
    if let page = responder as? UIViewController {
      groups[page, default: []].append(port)
    }
  }
  for (page, ports) in groups { state.select(ports, in: page) }
}
