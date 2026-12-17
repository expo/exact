import UIKit

final class SceneDatePicker: UIDatePicker {
  private var applying = false
  private weak var host: SessionView?

  func apply(_ view: SessionView, _ id: UInt32, _ snapshot: Snapshot) {
    applying = true
    defer { applying = false }
    let isTime = snapshot.node(id)?.kind == SceneKind.time.rawValue
    if host == nil || (datePickerMode == .time) != isTime {
      minimumDate = nil
      maximumDate = nil
      datePickerMode = isTime ? .time : .date
    }
    if host == nil {
      host = view
      preferredDatePickerStyle = .compact
      calendar = PickerValue.calendar
      timeZone = .gmt
      addAction(UIAction { [weak self] _ in self?.changed() }, for: .valueChanged)
    }

    // ColourScopes applies accent-color to tintColor, including inherited and dynamic colours.
    accessibilityLabel = snapshot.name(id)
    let value = PickerValue(
      isTime: isTime, text: snapshot.text(id), bounds: snapshot.row(id, .formcontrol))
    if minimumDate != value.lower || maximumDate != value.upper {
      minimumDate = nil
      maximumDate = value.upper
      minimumDate = value.lower
    }
    if date != value.chosen { setDate(value.chosen, animated: false) }
    accessibilityValue = value.valid ? PickerValue.display(value.chosen, isTime: isTime) : nil
  }

  private func changed() {
    guard !applying, isEnabled, let host, let id = UInt32(exactly: tag),
      host.views[id] === self, let snapshot = host.snapshot, !snapshot.inert(id),
      let input = snapshot.nativeTarget(id),
      snapshot.acceptsTarget(id, generation: input.target.generation),
      let value = PickerValue.display(date, isTime: datePickerMode == .time)
    else { return }
    accessibilityValue = value
    guard host.nativeInput(input, .controlinput, value: value) else { return }
    host.nativeInput(input, .controlchange, value: value)
  }
}

extension SessionView {
  func syncDatePicker(_ id: UInt32) {
    guard let picker = views[id] as? SceneDatePicker, let snapshot else { return }
    picker.apply(self, id, snapshot)
  }
}
