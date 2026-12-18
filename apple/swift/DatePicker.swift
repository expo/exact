import UIKit

/// Keep an empty field distinct from the month the calendar opens on.
final class SceneDatePicker: UIButton, UICalendarSelectionSingleDateDelegate,
  UIPopoverPresentationControllerDelegate
{
  private weak var host: SessionView?
  private weak var sheet: UINavigationController?
  private weak var selection: UICalendarSelectionSingleDate?
  private var target: NativeTarget?
  private var value: PickerValue?

  func apply(_ view: SessionView, _ id: UInt32) {
    guard let snapshot = view.snapshot else { return }
    if host == nil {
      configuration = .gray()
      addTarget(self, action: #selector(openCalendar), for: .primaryActionTriggered)
    }
    let day = PickerValue(
      isTime: false, text: snapshot.text(id), bounds: snapshot.row(id, .formcontrol))
    if let input = target?.target,
      input.node != id || host !== view || !snapshot.acceptsTarget(id, generation: input.generation)
        || snapshot.inert(id) || day != value
    {
      close()
    }
    host = view
    value = day
    let title =
      day.valid
      ? day.chosen.formatted(
        Date.FormatStyle(date: .abbreviated, time: .omitted, calendar: day.calendar)) : nil
    configuration?.title = title
    configuration?.image = day.valid ? nil : UIImage(systemName: "calendar")
    accessibilityLabel = snapshot.name(id)
    accessibilityValue = title
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    if window == nil { close() }
  }

  @objc private func openCalendar() {
    guard sheet == nil, let host, let id = UInt32(exactly: tag), host.views[id] === self,
      isEnabled, let snapshot = host.snapshot, !snapshot.inert(id),
      let input = snapshot.nativeTarget(id),
      snapshot.acceptsTarget(id, generation: input.target.generation), let value, !value.emptyRange,
      let owner = sequence(first: next, next: { $0?.next }).compactMap({ $0 as? UIViewController })
        .first,
      owner.presentedViewController == nil, owner.view.window != nil
    else { return }
    let days = UICalendarView()
    days.calendar = value.calendar
    days.timeZone = value.calendar.timeZone
    days.backgroundColor = .systemBackground
    // A missing upper bound includes every four-digit year. An authored upper day is inclusive.
    let calendar = value.calendar
    guard let first = value.lower ?? calendar.date(from: DateComponents(year: 1, month: 1, day: 1)),
      let after = value.upper.flatMap({ calendar.date(byAdding: .day, value: 1, to: $0) })
        ?? calendar.date(from: DateComponents(year: 10000, month: 1, day: 1)), first < after
    else { return }
    days.availableDateRange = DateInterval(start: first, end: after.addingTimeInterval(-1))
    let components = value.calendar.dateComponents([.year, .month, .day], from: value.chosen)
    days.visibleDateComponents = components
    let choice = UICalendarSelectionSingleDate(delegate: self)
    days.selectionBehavior = choice
    choice.selectedDate = value.valid ? components : nil
    let page = UIViewController()
    page.view = days
    page.title = accessibilityLabel
    page.edgesForExtendedLayout = []
    page.navigationItem.rightBarButtonItem = UIBarButtonItem(
      barButtonSystemItem: .cancel, target: self, action: #selector(close))
    let panel = UINavigationController(rootViewController: page)
    panel.modalPresentationStyle = .popover
    panel.preferredContentSize = days.intrinsicContentSize
    panel.popoverPresentationController?.sourceView = self
    panel.popoverPresentationController?.sourceRect = bounds
    panel.presentationController?.delegate = self
    sheet = panel
    selection = choice
    target = input
    owner.present(panel, animated: true)
  }

  func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
    if presentationController.presentedViewController === sheet { close() }
  }

  @objc private func close() {
    let panel = sheet
    sheet = nil
    target = nil
    selection = nil
    if panel?.presentingViewController != nil { panel?.dismiss(animated: true) }
  }

  func dateSelection(_ selection: UICalendarSelectionSingleDate, didSelectDate day: DateComponents?)
  {
    guard self.selection === selection, let sheet, sheet.presentingViewController != nil,
      !sheet.isBeingDismissed, let value, let host, let target
    else { return }
    close()
    let id = target.target.node
    guard let day, isEnabled, !value.emptyRange, window != nil, host.views[id] === self,
      let snapshot = host.snapshot, !snapshot.inert(id),
      snapshot.acceptsTarget(id, generation: target.target.generation),
      let date = value.calendar.date(from: day), value.lower.map({ $0 <= date }) ?? true,
      value.upper.map({ date <= $0 }) ?? true,
      let text = PickerValue.display(date, isTime: false, zone: value.calendar.timeZone)
    else { return }
    // Both events belong to the same shown day, even if the input action replaces the field.
    guard host.postNativeInput(target, .controlinput, value: text) else { return }
    let changed = host.postNativeInput(target, .controlchange, value: text)
    host.runPosted(shown: true)
    if changed { host.runPosted(shown: true) }
  }
}
