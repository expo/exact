import UIKit

/// The calendar with a time below it, for a date and time without a zone.
final class SceneDateTimePicker: SceneTimePicker {
  override var kind: PickerValue.Kind { .dateTime }
  override var symbol: String { "calendar.badge.clock" }

  override func open(_ picker: UIDatePicker, in _: UINavigationController) {
    picker.datePickerMode = .dateAndTime
    picker.preferredDatePickerStyle = .inline
  }
}
