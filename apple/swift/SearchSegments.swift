import UIKit

final class SearchSegments: UISegmentedControl {
  private weak var host: SessionView?
  private var generation: UInt32 = 0

  func apply(_ host: SessionView, _ id: UInt32) {
    guard let scene = host.snapshot, let node = scene.node(id) else { return }
    self.host = host
    tag = Int(id)
    generation = node.generation
    let options = scene.children(id)
    if numberOfSegments != options.count {
      removeAllSegments()
      for (i, child) in options.enumerated() {
        insertSegment(withTitle: scene.text(child), at: i, animated: false)
      }
    } else {
      for (i, child) in options.enumerated() { setTitle(scene.text(child), forSegmentAt: i) }
    }
    let selected = scene.text(id)
    selectedSegmentIndex =
      options.firstIndex { scene.name($0).utf8.elementsEqual(selected.utf8) } ?? 0
    accessibilityLabel = scene.name(id)
    isEnabled = scene.acceptsTarget(id, generation: generation)
    addTarget(self, action: #selector(choose), for: .valueChanged)
  }

  @objc private func choose() {
    let id = UInt32(tag)
    guard let host, host.views[id] === self, let scene = host.snapshot,
      scene.acceptsTarget(id, generation: generation)
    else { return }
    let options = scene.children(id)
    guard options.indices.contains(selectedSegmentIndex) else { return }
    let value = scene.name(options[selectedSegmentIndex])
    if !scene.text(id).utf8.elementsEqual(value.utf8) { host.deliverSelectValue(id, value) }
  }
}
