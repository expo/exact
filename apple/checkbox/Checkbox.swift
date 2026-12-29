import UIKit

@MainActor func checkboxConfiguration(_ checked: Bool, mixed: Bool = false)
  -> UIButton.Configuration
{
  var face = UIButton.Configuration.plain()
  let symbol = mixed ? "minus.square.fill" : checked ? "checkmark.square.fill" : "square"
  face.image = UIImage(systemName: symbol)
  return face
}

/// The scene owns the checked state. A handler can leave the box as it was.
final class SceneCheckbox: UIButton {
  weak var host: SessionView?

  override init(frame: CGRect) {
    super.init(frame: frame)
    addTarget(self, action: #selector(toggle), for: .primaryActionTriggered)
  }

  required init?(coder: NSCoder) { fatalError() }

  override func accessibilityActivate() -> Bool {
    guard isEnabled, isUserInteractionEnabled else { return false }
    sendActions(for: .primaryActionTriggered)
    return true
  }

  override func traitCollectionDidChange(_ previous: UITraitCollection?) {
    super.traitCollectionDidChange(previous)
    guard let previous, let face = configuration,
      previous.preferredContentSizeCategory != traitCollection.preferredContentSizeCategory
        || previous.legibilityWeight != traitCollection.legibilityWeight
    else { return }
    // With fixed bounds UIKit keeps the old symbol even after a layout pass.
    configuration = nil
    configuration = face
  }

  func apply(_ view: SessionView, _ id: UInt32) {
    guard let snapshot = view.snapshot else { return }
    let control: ExactSceneFormControl? = snapshot.row(id, .formcontrol)
    let flags = control?.flags ?? 0
    isSelected = flags & 1 != 0
    configuration = checkboxConfiguration(isSelected, mixed: flags & 2 != 0)
    view.bindTogglePress(self, flags, for: .primaryActionTriggered)
  }

  @objc private func toggle() {
    guard let host, let id = UInt32(exactly: tag), host.views[id] === self, isEnabled else {
      return
    }
    host.deliverToggle(id, !isSelected) {}
  }
}
