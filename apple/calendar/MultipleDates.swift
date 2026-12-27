import UIKit

final class SceneMultipleDates: UICalendarView, UICalendarSelectionMultiDateDelegate {
  private weak var host: SessionView?
  private var generation: UInt32?
  private var limits: PickerValue?

  // UIKit exposes the month controls and each day separately.
  override var isAccessibilityElement: Bool {
    get { false }
    set {}
  }

  override var accessibilityTraits: UIAccessibilityTraits {
    get { [] }
    set {}
  }

  func apply(_ view: SessionView, _ id: UInt32) {
    guard let scene = view.snapshot, let node = scene.node(id) else { return }
    let bounds: ExactSceneFormControl? = scene.row(id, .formcontrol)
    let value = PickerValue(.day, text: "", bounds: bounds)
    let fresh = host !== view || generation != node.generation
    host = view
    generation = node.generation
    isUserInteractionEnabled = node.flags & SceneFlag.disabled == 0 && !scene.inert(id)
    guard let range = value.availableDays else {
      selectionBehavior = nil
      limits = nil
      isUserInteractionEnabled = false
      return
    }
    let reset = fresh || limits != value
    if reset {
      selectionBehavior = nil
      calendar = value.calendar
      timeZone = value.calendar.timeZone
      availableDateRange = range
      limits = value
      selectionBehavior = UICalendarSelectionMultiDate(delegate: self)
    }
    guard let selection = selectionBehavior as? UICalendarSelectionMultiDate else { return }
    let keys = Set(scene.text(id).split(separator: ",").map(String.init))
    if !reset && keys == Set(selection.selectedDates.compactMap(value.selectedDay)) { return }
    let days = keys.sorted().compactMap { key -> DateComponents? in
      let day = PickerValue(.day, text: key, bounds: bounds)
      guard day.valid else { return nil }
      let parts = value.calendar.dateComponents([.year, .month, .day], from: day.chosen)
      return value.selectedDay(parts) == key ? parts : nil
    }
    if reset {
      visibleDateComponents =
        days.first
        ?? value.calendar.dateComponents([.year, .month, .day], from: value.lower ?? value.chosen)
    }
    selection.setSelectedDates(days, animated: false)
  }

  func multiDateSelection(
    _ selection: UICalendarSelectionMultiDate, didSelectDate day: DateComponents
  ) {
    send(selection)
  }

  func multiDateSelection(
    _ selection: UICalendarSelectionMultiDate, didDeselectDate day: DateComponents
  ) {
    send(selection)
  }

  private func send(_ selection: UICalendarSelectionMultiDate) {
    guard selectionBehavior === selection, let limits, let host, let id = UInt32(exactly: tag),
      host.views[id] === self, window != nil, isUserInteractionEnabled,
      let scene = host.snapshot, !scene.inert(id), let target = scene.nativeTarget(id),
      target.target.generation == generation
    else { return }
    let keys = selection.selectedDates.compactMap(limits.selectedDay)
    guard keys.count == selection.selectedDates.count else { return }
    let text = keys.sorted().joined(separator: ",")
    let runs = [SceneNativeEvent.controlinput, .controlchange].count {
      host.postNativeInput(target, $0, value: text)
    }
    for _ in 0..<runs { host.runPosted(shown: true, activation: true) }
  }
}
