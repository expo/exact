import UIKit

struct ExactSceneFormControl {
  let flags: UInt32
  let min, max, step: Float
}

extension Probe {
  static func checkDates() async {
    var checks = 0
    let window = UIWindow(frame: UIScreen.main.bounds)
    window.isHidden = false
    defer { window.isHidden = true }
    var forms = 0
    precondition(dateLanguages == ["", "ar", "de", "fr"])
    for index in UInt32(1)...12 {
      let category = textSizeCategory(index)!
      window.traitOverrides.preferredContentSizeCategory = category
      window.updateTraitsIfNeeded()
      let traits = UITraitCollection { traits in
        traits.preferredContentSizeCategory = category
        traits.displayScale = 3
      }
      let snapshot = SessionButtonSnapshot(faces: [:], traits: traits, symbols: [:])!
      for (tag, title) in zip(dateLanguages, ["Alpha", "العربية", "Größe", "Français"]) {
        let button = UIButton(type: .system)
        button.accessibilityLanguage = tag.isEmpty ? nil : tag
        window.addSubview(button)
        defer { button.removeFromSuperview() }
        button.updateTraitsIfNeeded()
        func check(_ key: UInt32, _ face: UIButton.Configuration) async {
          button.configuration = face
          button.updateConfiguration()
          let fit = button.sizeThatFits(CGSize(width: 4096, height: 4096))
          button.bounds.size = fit
          button.layoutIfNeeded()
          let caption = face.title ?? ""
          let answer = await Task.detached {
            precondition(!Thread.isMainThread)
            var text = caption
            return text.withUTF8 {
              snapshot.measure(
                ButtonFace(style: 0, size: key), titleBytes: $0, symbol: .zero, width: -1)!
            }
          }.value
          var error = max(abs(answer.size.width - fit.width), abs(answer.size.height - fit.height))
          if !caption.isEmpty {
            let label = button.titleLabel!
            let line = label.convert(CGPoint.zero, to: button).y + label.font.ascender
            error = max(error, abs(answer.baseline - line))
          }
          precondition(
            error * traits.displayScale <= 1.001,
            "\(key) \(title) \(category.rawValue) measured \(answer), expected \(fit)")
          forms += 1
        }
        for (i, key) in popupKeys.enumerated() {
          button.semanticContentAttribute = i == 0 ? .forceLeftToRight : .forceRightToLeft
          for size in UInt32(0)...4 {
            var face = size == 0 ? .plain() : reference(ButtonFace(style: 1, size: size))
            face.indicator = .popup
            face.contentInsets = .zero
            face.titleLineBreakMode = .byTruncatingTail
            face.title = title
            await check(key | size, face)
          }
        }
        button.semanticContentAttribute = tag == "ar" ? .forceRightToLeft : .forceLeftToRight
        for symbol in ["square", "checkmark.square.fill", "minus.square.fill"] {
          var face = UIButton.Configuration.plain()
          face.image = UIImage(systemName: symbol)
          await check(checkboxKey, face)
        }
      }
      guard [4, 10, 12].contains(index) else { continue }
      for limit in [UInt32(0), 4] {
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
            button.traitOverrides.preferredContentSizeCategory =
              limit == 0 ? category : min(category, .large)
            button.traitOverrides.displayScale = traits.displayScale
            // An image outside a window keeps the text size of the system.
            window.addSubview(button)
            defer { button.removeFromSuperview() }
            button.updateTraitsIfNeeded()
            button.configuration = face
            func measured(_ width: Int32) async -> (size: CGSize, baseline: CGFloat) {
              await Task.detached {
                precondition(!Thread.isMainThread)
                var key = tag + iso
                return key.withUTF8 {
                  snapshot.measure(
                    ButtonFace(style: 0, size: UInt32(tag.utf8.count) | (limit << 8)),
                    titleBytes: $0, symbol: .zero, width: width)!
                }
              }.value
            }
            let natural = await measured(-1).size
            let minimum = await measured(0).size.width
            precondition(iso.isEmpty || minimum < natural.width, "\(tag) \(iso) cannot wrap")
            for width in iso.isEmpty ? [4096] : [4096, minimum, 88.5, 112.25, 148, 220] {
              let fit = button.sizeThatFits(CGSize(width: width, height: 4096))
              let answer = await measured(width == 4096 ? -1 : Int32(width * 64))
              button.frame = CGRect(x: 0, y: 0, width: min(width, fit.width), height: fit.height)
              button.layoutIfNeeded()
              var error = max(
                abs(button.bounds.width - min(width, answer.size.width)),
                abs(fit.height - answer.size.height))
              if !iso.isEmpty {
                let label = button.titleLabel!
                let line = label.convert(CGPoint.zero, to: button).y + label.font.ascender
                error = max(error, abs(line - answer.baseline))
              }
              if width == minimum { error = max(error, fit.width - width) }
              precondition(
                error * traits.displayScale <= 1.001,
                "\(tag) \(iso) \(category.rawValue) in \(width) measured \(answer), expected \(fit)"
              )
              checks += 1
            }
          }
        }
      }
    }
    print("FORM_METRICS_PASSED \(forms)")
    let locales = [Locale.current] + dateLanguages.dropFirst().map { Locale(identifier: $0) }
    let zone = TimeZone.current
    // Samoa had no 30 December 2011.
    for name in [zone.identifier, "Pacific/Apia"] {
      setenv("TZ", name, 1)
      NSTimeZone.resetSystemTimeZone()
      precondition(TimeZone.current.identifier == name)
      for text in [
        "", "2026-09-28", "2024-02-29", "2026-02-29", "2026-13-01", "2026-9-28", "+026-09-28",
        "0000-01-01", "0001-01-01", "1500-02-28", "1500-02-29", "1582-10-04", "1582-10-05",
        "1582-10-14", "1582-10-15", "1900-02-29", "2000-02-29", "2011-12-30", "9999-12-31",
        "2026-09-28,2026-09-29", "٢٠٢٦-٠٩-٢٨",
      ] {
        for locale in locales {
          let shown = PickerValue(.day, text: text, bounds: nil, locale: locale).title
          let read = await Task.detached { dateTitle(text, locale) }.value
          precondition(read == shown, "\(name) \(text): \(read ?? "-"), shown \(shown ?? "-")")
        }
      }
    }
    unsetenv("TZ")
    NSTimeZone.resetSystemTimeZone()
    // A session can start before its view has a window, with no category of its own.
    let sizes = [
      UIContentSizeCategory.unspecified,
      textSizeTraits(.current, upTo: nil)
        .preferredContentSizeCategory,
    ].map { category in
      let traits = UITraitCollection { traits in
        traits.preferredContentSizeCategory = category
        traits.displayScale = 3
      }
      var key = "2026-09-28"
      return key.withUTF8 {
        DateMetrics(faces: [:], traits: traits, symbols: [:])!.measure(
          ButtonFace(style: 0, size: 0), titleBytes: $0, symbol: .zero, width: -1)!.size
      }
    }
    precondition(sizes[0] == sizes[1], "unspecified \(sizes[0]), system \(sizes[1])")
    print("DATE_METRICS_PASSED \(checks)")
  }
}
