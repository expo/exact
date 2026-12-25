import UIKit

/// The calendar with a time below it, for a date and time without a zone.
final class SceneDateTimePicker: SceneTimePicker {
  private var day: Date?

  override var kind: PickerValue.Kind { .dateTime }
  override var symbol: String { "calendar.badge.clock" }

  override func content(_ picker: UIDatePicker, in panel: UINavigationController) -> UIView {
    picker.datePickerMode = .dateAndTime
    picker.preferredDatePickerStyle = .inline
    day = picker.calendar.startOfDay(for: picker.date)
    picker.addTarget(self, action: #selector(settle), for: .valueChanged)
    // A phone in landscape is not as tall as the calendar and the time.
    let scroll = UIScrollView()
    scroll.addSubview(picker)
    picker.translatesAutoresizingMaskIntoConstraints = false
    let area = scroll.contentLayoutGuide
    NSLayoutConstraint.activate([
      picker.topAnchor.constraint(equalTo: area.topAnchor),
      picker.bottomAnchor.constraint(equalTo: area.bottomAnchor),
      picker.leadingAnchor.constraint(equalTo: area.leadingAnchor),
      picker.trailingAnchor.constraint(equalTo: area.trailingAnchor),
      picker.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor),
    ])
    let sheet = panel.popoverPresentationController?.adaptiveSheetPresentationController
    sheet?.detents = [
      .custom { [weak picker, weak panel] _ in
        guard let picker, let panel else { return nil }
        return panel.navigationBar.frame.maxY + picker.frame.height
      }
    ]
    return scroll
  }

  /// A chosen day can move the time into the limits. UIKit goes on showing the time from before
  /// until the limits change.
  @objc private func settle(_ picker: UIDatePicker) {
    let (date, lower, upper) = (picker.date, picker.minimumDate, picker.maximumDate)
    let next = picker.calendar.startOfDay(for: date)
    guard next != day else { return }
    day = next
    (picker.minimumDate, picker.maximumDate) = (nil, nil)
    picker.setDate(date, animated: false)
    (picker.minimumDate, picker.maximumDate) = (lower, upper)
  }
}
