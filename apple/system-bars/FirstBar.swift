import UIKit

/// From iOS 26, the first bar of a process loads the system's glass, which holds the main thread
/// for several frames. An app that starts without a bar would drop them in its first push, so it
/// lays out a bar that nobody sees while its first page rests.
@MainActor func prepareFirstBar(_ host: SessionView) {
  guard #available(iOS 26.0, tvOS 26.0, *), !host.navigation.isEmpty else { return }
  // The request runs in the default mode, so it waits while a finger or its momentum scrolls.
  host.perform(#selector(SessionView.layOutFirstBar), with: nil, afterDelay: 0.5)
}

extension SessionView {
  @objc fileprivate func layOutFirstBar() {
    let stacks = navigation.values
    guard let window, stacks.allSatisfy(\.isNavigationBarHidden) else { return }
    if stacks.contains(where: { $0.transitionCoordinator != nil }) { return prepareFirstBar(self) }
    let bar = UINavigationBar(frame: CGRect(x: 0, y: 0, width: window.bounds.width, height: 54))
    let page = UINavigationItem()
    page.rightBarButtonItem = UIBarButtonItem(systemItem: .action)
    bar.items = [UINavigationItem(), page]
    UIView.performWithoutAnimation {
      // UIKit makes the glass only in a window. The bar leaves before the next frame.
      window.insertSubview(bar, at: 0)
      bar.layoutIfNeeded()
      bar.removeFromSuperview()
    }
  }
}
