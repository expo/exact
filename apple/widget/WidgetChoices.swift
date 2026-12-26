// A widget whose Edit Widget sheet offers choices (LLP 1126.000 D12).
import AppIntents
import WidgetKit

protocol WidgetChoices: WidgetConfigurationIntent {
  /// Each parameter's name with the value that the person chose.
  var choices: [(String, String?)] { get }
}

struct ChoicesProvider<Choices: WidgetChoices>: AppIntentTimelineProvider {
  let kind: String

  private func chosen(_ entry: WidgetEntry, _ choices: Choices) -> WidgetEntry {
    var entry = entry
    let chosen = choices.choices.flatMap { name, value in value.map { [name, $0] } ?? [] }
    entry.choices = chosen.joined(separator: "\0")
    return entry
  }

  func placeholder(in context: Context) -> WidgetEntry {
    WidgetProvider(kind: kind).placeholder(in: context)
  }

  func snapshot(for choices: Choices, in context: Context) async -> WidgetEntry {
    chosen(WidgetProvider(kind: kind).snapshot(context), choices)
  }

  func timeline(for choices: Choices, in context: Context) async -> Timeline<WidgetEntry> {
    let entries = WidgetProvider(kind: kind).saved(context)
    return Timeline(entries: entries.map { chosen($0, choices) }, policy: .never)
  }
}
