import Foundation

/// Exchange civil days and wall times in UTC on both Apple hosts.
struct PickerValue {
  let lower: Date?, upper: Date?, chosen: Date
  let valid: Bool, emptyRange: Bool

  private static func formatter(_ format: String, proleptic: Bool = false) -> DateFormatter {
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.calendar = Calendar(identifier: .gregorian)
    f.calendar.timeZone = .gmt
    f.timeZone = .gmt
    f.defaultDate = Date(timeIntervalSince1970: 0)
    f.dateFormat = format
    if proleptic { f.gregorianStartDate = .distantPast }
    return f
  }

  private static let clock = formatter("HH:mm")
  private static let day = formatter("yyyy-MM-dd")
  private static let scene = formatter("yyyy-MM-dd", proleptic: true)
  static let calendar: Calendar = day.calendar
  private static let cutover = Date(timeIntervalSince1970: -141_427 * 86_400)

  init(isTime: Bool, text: String, bounds: ExactSceneFormControl?) {
    let format = isTime ? Self.clock : Self.scene
    // Epoch days are proleptic. Native calendars switch from Julian October 4 to Gregorian 15.
    func native(_ date: Date, last: Bool = false) -> Date {
      guard !isTime, date < Self.cutover else { return date }
      if date.timeIntervalSince(Self.cutover) < -10 * 86_400 {
        return Self.day.date(from: format.string(from: date)) ?? date
      }
      return last ? Self.cutover.addingTimeInterval(-86_400) : Self.cutover
    }
    func bound(_ bit: UInt32, _ raw: Float?) -> Date? {
      guard let raw, let bounds, bounds.flags & bit != 0 else { return nil }
      return native(
        Date(timeIntervalSince1970: Double(raw) * (isTime ? 60 : 86_400)), last: bit == 16)
    }
    lower = bound(8, bounds?.min)
    let end = bound(16, bounds?.max)
    let reversed = if let lower, let end { lower > end } else { false }
    emptyRange = reversed && bounds.map { $0.min <= $0.max } == true
    upper = emptyRange ? lower : (reversed ? nil : end)
    let value: Date
    let parsed = text.utf8.count == (isTime ? 5 : 10) ? format.date(from: text) : nil
    if let date = parsed, format.string(from: date) == text {
      value = native(date)
      valid = !emptyRange && Self.display(value, isTime: isTime) == text
    } else {
      valid = false
      let local = Date(timeIntervalSinceNow: Double(TimeZone.current.secondsFromGMT()))
      value = format.date(from: format.string(from: local)) ?? local
    }
    chosen = max(lower ?? .distantPast, min(upper ?? value, value))
  }

  static func display(_ value: Date, isTime: Bool) -> String? {
    let text = (isTime ? clock : day).string(from: value)
    guard text.utf8.count == (isTime ? 5 : 10) else { return nil }
    if text.hasSuffix("00-02-29"), calendar.component(.year, from: value) % 400 != 0 { return nil }
    return text
  }
}
