import Foundation

/// Both Apple hosts read calendar days and wall times independently of the device time zone.
struct PickerValue {
  let lower: Date?
  let upper: Date?
  let chosen: Date
  let valid: Bool

  static let calendar: Calendar = {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = .gmt
    return calendar
  }()

  private static let iso = Date.ISO8601FormatStyle(timeZone: .gmt).year().month().day()

  init(isTime: Bool, text: String, bounds: ExactSceneFormControl?) {
    func bound(_ bit: UInt32, _ raw: Float?) -> Date? {
      guard let raw, let bounds, bounds.flags & bit != 0 else { return nil }
      return Date(timeIntervalSince1970: Double(raw) * (isTime ? 60 : 86_400))
    }
    lower = bound(8, bounds?.min)
    var upper = bound(16, bounds?.max)
    if let lower, let end = upper, end < lower { upper = nil }
    self.upper = upper
    let parsed = Self.parse(text, isTime: isTime)
    valid = parsed != nil
    var date = parsed ?? Self.localNow(isTime)
    if let lower { date = max(date, lower) }
    if let upper { date = min(date, upper) }
    chosen = date
  }

  private static func localNow(_ isTime: Bool) -> Date {
    let now = Date()
    let local = now.addingTimeInterval(Double(TimeZone.current.secondsFromGMT(for: now)))
    let today = calendar.startOfDay(for: local)
    guard isTime else { return today }
    // Anchor wall times on the same UTC day as their bounds, including during DST changes.
    return Date(timeIntervalSince1970: floor(local.timeIntervalSince(today) / 60) * 60)
  }

  private static func parse(_ value: String, isTime: Bool) -> Date? {
    let date: Date
    if isTime {
      guard value.utf8.count == 5, let h = Int(value.prefix(2)), let m = Int(value.suffix(2))
      else { return nil }
      date = Date(timeIntervalSince1970: Double(h * 60 + m) * 60)
    } else {
      guard value.utf8.count == 10, !value.hasPrefix("0000"), let day = try? iso.parse(value)
      else { return nil }
      date = day
    }
    return display(date, isTime: isTime) == value ? date : nil
  }

  static func display(_ value: Date, isTime: Bool) -> String {
    guard isTime else { return iso.format(value) }
    let hour = calendar.component(.hour, from: value)
    return String(format: "%02d:%02d", hour, calendar.component(.minute, from: value))
  }
}
