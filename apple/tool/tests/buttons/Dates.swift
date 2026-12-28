import UIKit

struct ExactSceneFormControl {
  let flags: UInt32
  let min, max, step: Float
}

typealias CaptionSnapshot = ButtonSnapshot
let dateLanguages = ["", "ar", "de", "fr"]

extension Probe {
  static func checkDates() async {
    var checks = 0
    for category in [
      UIContentSizeCategory.large, .accessibilityExtraLarge, .accessibilityExtraExtraExtraLarge,
    ] {
      let traits = UITraitCollection { traits in
        traits.preferredContentSizeCategory = category
        traits.displayScale = 3
      }
      let snapshot = DateMetrics(faces: [:], traits: traits, symbols: [:])!
      for tag in dateLanguages {
        for iso in ["2026-09-28", "2024-02-29", ""] {
          let calendar = Calendar(identifier: .gregorian)
          let parts = iso.split(separator: "-").compactMap { Int($0) }
          var face = UIButton.Configuration.gray()
          if iso.isEmpty {
            face.image = UIImage(systemName: "calendar")
          } else {
            let day = calendar.date(
              from: DateComponents(year: parts[0], month: parts[1], day: parts[2]))!
            face.title = day.formatted(
              Date.FormatStyle(
                date: .abbreviated, time: .omitted,
                locale: tag.isEmpty ? .current : Locale(identifier: tag), calendar: calendar,
                timeZone: calendar.timeZone))
          }
          let button = UIButton(type: .system)
          button.semanticContentAttribute = tag == "ar" ? .forceRightToLeft : .forceLeftToRight
          button.traitOverrides.preferredContentSizeCategory = category
          button.traitOverrides.displayScale = traits.displayScale
          button.updateTraitsIfNeeded()
          button.configuration = face
          let expected = button.sizeThatFits(CGSize(width: 4096, height: 4096))
          let measured = await Task.detached {
            var key = tag + iso
            return key.withUTF8 {
              snapshot.measure(
                ButtonFace(style: 0, size: UInt32(tag.utf8.count)),
                titleBytes: $0, symbol: .zero, width: -1)!.size
            }
          }.value
          let error = max(
            abs(expected.width - measured.width), abs(expected.height - measured.height))
          precondition(
            error * traits.displayScale <= 1.001,
            "\(tag) \(iso) \(category) measured \(measured), expected \(expected)")
          checks += 1
        }
      }
    }
    print("DATE_METRICS_PASSED \(checks)")
  }
}
