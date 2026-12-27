// The choices of the Edit Widget sheet: the intent and the rows of the app (LLP 1126.000 D12, D14).
import AppIntents

@available(iOS 17.0, *)
protocol WidgetChoices: WidgetConfigurationIntent {
  /// Each parameter's name with the value that the person chose.
  var choices: [(String, String?)] { get }
}

/// One row of the list that the app last saved for a kind of `intents.entities`.
private struct SavedRow: Decodable {
  let id, title: String
  let description, within: String?
}

private func saved(_ kind: String) -> [SavedRow] {
  guard let file = widgetFolder()?.appendingPathComponent("\(kind).rows"),
    let data = try? Data(contentsOf: file)
  else { return [] }
  return (try? JSONDecoder().decode([SavedRow].self, from: data)) ?? []
}

/// The build writes one type for each kind.
@available(iOS 17.0, *)
protocol WidgetRow: AppEntity where ID == String {
  static func kind() -> String
  /// The name of one row, which stands for a row that the list no longer has.
  static func name() -> String
  init(id: String, title: String, detail: String?)
}

@available(iOS 17.0, *)
extension WidgetRow {
  private init(_ row: SavedRow) {
    self.init(id: row.id, title: row.title, detail: row.description)
  }

  /// The rows within `parent`, or all without one, that hold `text`.
  static func offered(_ text: String = "", within parent: String? = nil) -> [Self] {
    let rows = saved(kind()).filter { row in
      let texts = [row.title, row.description].compactMap(\.self)
      return (parent == nil || row.within == nil || row.within == parent)
        && (text.isEmpty || texts.contains { $0.localizedStandardContains(text) })
    }
    return rows.map(Self.init)
  }

  /// iOS asks for a chosen row again, and forgets the choice without an answer.
  static func chosen(_ ids: [String]) -> [Self] {
    let rows = saved(kind())
    return ids.map { id in
      rows.first { $0.id == id }.map(Self.init) ?? Self(id: id, title: name(), detail: nil)
    }
  }

  /// The chosen `id`, or nil when the app's list has it within another parent.
  static func kept(_ id: String?, within parent: String?) -> String? {
    guard let id, let parent, let other = saved(kind()).first(where: { $0.id == id })?.within
    else { return id }
    return other == parent ? id : nil
  }
}

@available(iOS 17.0, *)
func rowTitle(_ title: String, _ detail: String?) -> DisplayRepresentation {
  DisplayRepresentation(title: "\(title)", subtitle: detail.map { "\($0)" })
}
