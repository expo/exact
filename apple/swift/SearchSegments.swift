import UIKit

@objc(ExactSearchSegments) final class SearchSegments: UISegmentedControl {
  func apply(_ host: SessionView, _ id: UInt32) {
    guard let scene = host.snapshot, let generation = scene.node(id)?.generation else { return }
    let (titles, selected) = scene.searchOptions(id)
    if titles != (0..<numberOfSegments).map({ titleForSegment(at: $0) ?? "" }) {
      removeAllSegments()
      for (i, title) in titles.enumerated() {
        insertSegment(withTitle: title, at: i, animated: false)
      }
    }
    selectedSegmentIndex = selected
    accessibilityLabel = scene.name(id)
    isEnabled = scene.acceptsTarget(id, generation: generation)
    addAction(
      UIAction(identifier: .init("ExactSearchChoice")) { [weak host, weak self] _ in
        guard let host, let self, host.views[id] === self,
          let value = host.snapshot?.searchChoice(id, generation, self.selectedSegmentIndex)
        else { return }
        host.deliverSelectValue(id, value)
      }, for: .valueChanged)
  }
}
