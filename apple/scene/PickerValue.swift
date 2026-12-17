import Foundation

/// Exchange civil days and wall times in UTC on both Apple hosts.
struct PickerValue {
  let lower: Date?, upper: Date?, chosen: Date
  let valid: Bool

  static let calendar: Calendar = {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = .gmt
    return calendar
  }()

  private static func formatter(_ format: String, proleptic: Bool = false) -> DateFormatter {
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.calendar = calendar
    f.timeZone = .gmt
    f.defaultDate = Date(timeIntervalSince1970: 0)
    f.dateFormat = format
    if proleptic { f.gregorianStartDate = .distantPast }
    return f
  }

  private static let clock = formatter("HH:mm")
  private static let day = formatter("yyyy-MM-dd")
  private static let scene = formatter("yyyy-MM-dd", proleptic: true)

  init(isTime: Bool, text: String, bounds: ExactSceneFormControl?) {
    let format = isTime ? Self.clock : Self.day
    func bound(_ bit: UInt32, _ raw: Float?) -> Date? {
      guard let raw, let bounds, bounds.flags & bit != 0 else { return nil }
      let date = Date(timeIntervalSince1970: Double(raw) * (isTime ? 60 : 86_400))
      // Native calendars use Julian dates before 1582-10-15. Scene epoch days never do.
      guard !isTime, raw < -141_427 else { return date }
      // The calendar omits October 5–14. Keep the first or last representable day in range.
      if raw >= -141_437 { return format.date(from: bit == 8 ? "1582-10-15" : "1582-10-04") }
      return format.date(from: Self.scene.string(from: date))
    }
    lower = bound(8, bounds?.min)
    let end = bound(16, bounds?.max)
    upper = if let lower, let end, end < lower { nil } else { end }
    let value: Date
    if let date = format.date(from: text), Self.display(date, isTime: isTime) == text {
      valid = true
      value = date
    } else {
      valid = false
      let now = Date()
      let local = now.addingTimeInterval(Double(TimeZone.current.secondsFromGMT(for: now)))
      // Parsing the local clock again anchors it to the same UTC day as its bounds.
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
