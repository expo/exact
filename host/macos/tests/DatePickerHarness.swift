import AppKit

struct ExactSceneFormControl {
  let flags: UInt32
  let min: Float
  let max: Float
}
enum SceneKind: UInt32 { case date, time }
enum Table { case formcontrol }
struct Snapshot {
  var kind = SceneKind.date.rawValue
  var value = "2024-02-29"
  var limits: ExactSceneFormControl?
  var generation: UInt32 = 1
  var blocked = false
  func node(_ id: UInt32) -> Snapshot? { self }
  func row(_ id: UInt32, _ table: Table) -> ExactSceneFormControl? { limits }
  func text(_ id: UInt32) -> String { value }
  func inert(_ id: UInt32) -> Bool { blocked }
  func acceptsTarget(_ id: UInt32, generation: UInt32) -> Bool { generation == self.generation }
}
final class SessionView {
  var snapshot: Snapshot?
  var views = [UInt32: NSView]()
  var events = [String]()
}
func postMacControlValue(
  host: SessionView?, nodeId: UInt32, value: String, emitInput: Bool, emitChange: Bool
) {
  if emitInput { host?.events.append("input \(nodeId) \(value)") }
  if emitChange { host?.events.append("change \(nodeId) \(value)") }
}

MainActor.assumeIsolated {
  let _ = NSApplication.shared
  let host = SessionView()
  let picker = MacDatePicker(frame: .zero)
  var scene = Snapshot()
  @MainActor func apply(_ id: UInt32, disabled: Bool = false) {
    host.views[id] = picker
    host.snapshot = scene
    picker.configure(host, id, scene, disabled, "Start", "start")
  }
  @MainActor func edit(_ seconds: Double) {
    picker.dateValue = Date(timeIntervalSince1970: seconds)
    precondition(picker.sendAction(picker.action, to: picker.target))
  }
  scene.value = "1582-10-10"
  scene.limits = ExactSceneFormControl(flags: 24, min: -141437, max: -141428)
  apply(2)
  precondition(!picker.isEnabled && picker.minDate == picker.maxDate)
  edit(picker.dateValue.timeIntervalSince1970)
  precondition(host.events.isEmpty)
  scene.value = "1499-12-31"
  scene.limits = ExactSceneFormControl(flags: 24, min: -171664, max: -171664)
  apply(2)
  precondition(
    picker.isEnabled && PickerValue.display(picker.dateValue, isTime: false) == "1500-01-01")
  precondition(picker.minDate == picker.dateValue && picker.maxDate == picker.dateValue)
  scene.limits = nil
  apply(2)
  if let julian = PickerValue.calendar.date(from: DateComponents(year: 1500, month: 2, day: 29)),
    PickerValue.calendar.component(.day, from: julian) == 29
  {
    edit(julian.timeIntervalSince1970)
    precondition(host.events.isEmpty)
  }
  scene.value = "2024-02-29"
  scene.limits = ExactSceneFormControl(flags: 24, min: 19723, max: 20088)
  apply(2)
  precondition(picker.datePickerElements == .yearMonthDay)
  precondition(picker.dateValue.timeIntervalSince1970 == 1_709_164_800)
  precondition(picker.minDate?.timeIntervalSince1970 == 1_704_067_200)
  precondition(picker.maxDate?.timeIntervalSince1970 == 1_735_603_200)
  precondition(host.events.isEmpty)
  edit(1_710_028_800)
  precondition(host.events == ["input 2 2024-03-10", "change 2 2024-03-10"])
  host.events.removeAll()
  apply(2, disabled: true)
  precondition(!picker.isEnabled)
  edit(1_710_028_800)
  host.views.removeAll()
  picker.resetForRecycle(newId: 3)
  edit(1_710_028_800)
  scene.kind = SceneKind.time.rawValue
  scene.value = "02:30"
  scene.limits = nil
  apply(3)
  precondition(picker.datePickerElements == .hourMinute)
  precondition(picker.isEnabled && picker.minDate == nil && picker.maxDate == nil)
  precondition(picker.dateValue.timeIntervalSince1970 == 9_000)
  scene.limits = ExactSceneFormControl(flags: 24, min: 60, max: 90)
  apply(3)
  precondition(picker.dateValue.timeIntervalSince1970 == 5400)
  precondition(host.events.isEmpty)
  edit(3660)
  host.snapshot?.blocked = true
  edit(3720)
  host.snapshot?.blocked = false
  host.snapshot?.generation += 1
  edit(3780)
  host.views.removeAll()
  edit(3840)
  precondition(host.events == ["input 3 01:01", "change 3 01:01"])
}
