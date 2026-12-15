import Foundation

/// Both Apple hosts read calendar days and wall times independently of the device time zone.
struct PickerValue {
  let isTime: Bool
  let lower: Date?
  let upper: Date?
  let chosen: Date
  let valid: Bool

  static var calendar: Calendar {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = .gmt
    return calendar
  }

  private static var iso: Date.ISO8601FormatStyle {
    Date.ISO8601FormatStyle(timeZone: .gmt).year().month().day()
  }

  init(isTime: Bool, text: String, bounds: ExactSceneFormControl?) {
    self.isTime = isTime
    func bound(_ bit: UInt32, _ raw: Float?) -> Date? {
      guard let raw, let bounds, bounds.flags & bit != 0 else { return nil }
      return Date(timeIntervalSince1970: Double(raw) * (isTime ? 60 : 86_400))
    }
    let lower = bound(8, bounds?.min)
    var upper = bound(16, bounds?.max)
    if let lower, let end = upper, end < lower { upper = nil }
    self.lower = lower
    self.upper = upper
    let parsed = isTime ? Self.parseTime(text) : Self.parseDay(text)
    valid = parsed != nil
    var date = parsed ?? Self.localNow(isTime)
    if let lower { date = max(date, lower) }
    if let upper { date = min(date, upper) }
    chosen = date
  }

  private static func localNow(_ isTime: Bool) -> Date {
    var local = Calendar(identifier: .gregorian)
    local.timeZone = Calendar.current.timeZone
    let now = Date()
    if isTime {
      return clock(local.component(.hour, from: now), local.component(.minute, from: now))
    }
    let offset = local.timeZone.secondsFromGMT(for: now)
    return calendar.startOfDay(for: now.addingTimeInterval(Double(offset)))
  }

  private static func parseDay(_ value: String) -> Date? {
    guard value.utf8.count == 10, !value.hasPrefix("0000"), let day = try? iso.parse(value),
      iso.format(day) == value
    else { return nil }
    return day
  }

  // Anchor wall times and their bounds on the same UTC day, even across DST transitions.
  private static func clock(_ hour: Int, _ minute: Int) -> Date {
    Date(timeIntervalSince1970: Double(hour * 60 + minute) * 60)
  }

  private static func parseTime(_ value: String) -> Date? {
    guard value.utf8.count == 5, let h = Int(value.prefix(2)), let m = Int(value.suffix(2)),
      (0..<24).contains(h), (0..<60).contains(m)
    else { return nil }
    let time = clock(h, m)
    return display(time, isTime: true) == value ? time : nil
  }

  static func display(_ value: Date, isTime: Bool) -> String {
    guard isTime else { return iso.format(value) }
    return String(
      format: "%02d:%02d", calendar.component(.hour, from: value),
      calendar.component(.minute, from: value))
  }
}
