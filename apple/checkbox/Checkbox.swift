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

  func apply(_ view: SessionView, _ id: UInt32) {
    guard let snapshot = view.snapshot else { return }
    let control: ExactSceneFormControl? = snapshot.row(id, .formcontrol)
    let flags = control?.flags ?? 0
    isSelected = flags & 1 != 0
    configuration = checkboxConfiguration(isSelected, mixed: flags & 2 != 0)
    view.bindTogglePress(self, flags)
  }

  @objc private func toggle() {
    guard let host, let id = UInt32(exactly: tag), host.views[id] === self, isEnabled else {
      return
    }
    host.deliverToggle(id, !isSelected) {}
  }
}
