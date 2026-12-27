/// The standard titles in the language of the app's own texts. The menu bar comes before the
/// session, so this repeats the session's choice (`Plan::resolve_languages`). Another choice while
/// the app runs applies at its next launch.
private let macMenuTitles: [String: String] = {
  let info = Bundle.main.infoDictionary ?? [:]
  let tables = info["ExactMenuTables"] as? [String] ?? []
  let languages = macChosenLanguage(info).map { [$0] } ?? Locale.preferredLanguages
  let table = languages.lazy.compactMap { language -> String? in
    var tag = Substring(language)
    while true {
      if let table = tables.first(where: { $0.caseInsensitiveCompare(tag) == .orderedSame }) {
        return table
      }
      guard let end = tag.lastIndex(of: "-") else { return nil }
      tag = tag[..<end]
    }
  }.first
  let titles = info["ExactMenuTitles"] as? [String: Any] ?? [:]
  // The shared host also opens an app with one language, whose titles have no table.
  return titles[table ?? tables.first ?? ""] as? [String: String]
    ?? titles as? [String: String] ?? [:]
}()

func macMenuTitle(_ name: String) -> String { macMenuTitles[name] ?? name }

/// What `setLocale` chose in an earlier launch, where `apple/src/settings.rs` keeps it.
private func macChosenLanguage(_ info: [String: Any]) -> String? {
  guard let app = info["ExactLanguageChoice"] as? String else { return nil }
  let state = app == Bundle.main.bundleIdentifier ? "exact.state" : "exact.app.\(app).state"
  let kept = UserDefaults.standard.string(forKey: "\(state).#locale") ?? ""
  let tag = kept.trimmingCharacters(in: ["\""])
  return tag.isEmpty ? nil : tag
}
