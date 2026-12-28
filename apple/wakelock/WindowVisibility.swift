import Foundation

/// Observe each session independently. A notification samples all windows before
/// the consumer applies a shared result such as the display assertion.
@MainActor final class WindowVisibility: NSObject {
  private struct Sample {
    weak var view: SessionView?
    var visible: Bool
  }

  private var samples: [ObjectIdentifier: Sample] = [:]
  private let update: (SessionView, Bool, Bool) -> Void
  private let detach: (ObjectIdentifier) -> Void
  private let commit: () -> Void

  init(
    update: @escaping (_ view: SessionView, _ visible: Bool, _ changed: Bool) -> Void,
    detach: @escaping (ObjectIdentifier) -> Void,
    commit: @escaping () -> Void
  ) {
    self.update = update
    self.detach = detach
    self.commit = commit
  }

  func sync(_ view: SessionView) {
    if samples.isEmpty {
      for name in Self.notifications() {
        NotificationCenter.default.addObserver(
          self, selector: #selector(resample), name: name, object: nil)
      }
    }
    sample(view)
    commit()
  }

  func close(_ view: SessionView) {
    remove(ObjectIdentifier(view))
    commit()
  }

  private func remove(_ id: ObjectIdentifier) {
    samples[id] = nil
    if samples.isEmpty { NotificationCenter.default.removeObserver(self) }
    detach(id)
  }

  private func sample(_ view: SessionView) {
    let id = ObjectIdentifier(view)
    let visible = Self.foreground(view)
    let previous = samples[id]
    let changed = previous?.view !== view || previous?.visible != visible
    if changed { samples[id] = Sample(view: view, visible: visible) }
    // A new engine delivery can arrive without a change to the window.
    update(view, visible, changed)
  }

  @objc private func resample(_ note: Notification) {
    for (id, previous) in samples {
      if let view = previous.view {
        sample(view)
      } else {
        remove(id)
      }
    }
    commit()
  }
}
