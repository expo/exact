import UIKit

func templateScale(_ snapshot: Snapshot, _ id: UInt32) -> CGFloat? {
  guard let site: ExactSceneSite = snapshot.row(id, .site), site.grouped_edges & 256 == 0
  else { return nil }
  let scale = site.grouped_edges >> 14 & 3
  return scale == 0 ? nil : CGFloat(scale)
}

/// Descendants use this view as their ordinary placement parent. The root
/// itself never joins the window, even for the frame in which it is shared.
@MainActor func detachTemplate(_ host: SessionView, _ id: UInt32) -> Bool {
  guard let scene = host.snapshot, templateScale(scene, id) != nil else { return false }
  if let view = host.views[id], let node = scene.node(id) {
    view.removeFromSuperview()
    view.accessibilityElementsHidden = true
    view.bounds = CGRect(origin: .zero, size: node.frame.size)
  }
  return true
}
