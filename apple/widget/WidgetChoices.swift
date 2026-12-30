// A widget whose Edit Widget sheet offers choices (LLP 1126.000 D12).
import AppIntents
import WidgetKit

protocol WidgetChoices: WidgetConfigurationIntent {
  /// Each parameter's name with the value that the person chose.
  var choices: [(String, String?)] { get }
}

/// Widget labels and values cannot contain NUL, so it separates the names and values.
struct WidgetSelection {
  let bytes: [UInt8]

  init(_ choices: [(String, String?)] = []) {
    let fields = choices.flatMap { name, value in value.map { [name, $0] } ?? [] }
    bytes = Array(fields.joined(separator: "\0").utf8)
  }

  func apply(_ session: UnsafeMutableRawPointer) -> Bool {
    bytes.isEmpty || exact_widget_choose(session, bytes, bytes.count)
  }
}

struct ChoicesProvider<Choices: WidgetChoices>: AppIntentTimelineProvider {
  let kind: String

  func placeholder(in context: Context) -> WidgetEntry {
    WidgetProvider(kind: kind).placeholder(in: context)
  }

  func snapshot(for choices: Choices, in context: Context) async -> WidgetEntry {
    let provider = WidgetProvider(kind: kind)
    let size = context.displaySize
    let preview = context.isPreview
    let selection = WidgetSelection(choices.choices)
    var entry =
      if !preview && provider.refreshes {
        await Task.detached(priority: .userInitiated) {
          provider.snapshot(size, isPreview: false)
        }.value
      } else {
        provider.snapshot(size, isPreview: preview)
      }
    entry.choices = selection
    return entry
  }

  func timeline(for choices: Choices, in context: Context) async -> Timeline<WidgetEntry> {
    let provider = WidgetProvider(kind: kind)
    let size = context.displaySize
    let selection = WidgetSelection(choices.choices)
    if provider.refreshes {
      let (entries, next) = await Task.detached(priority: .userInitiated) {
        provider.timelineData(size, choices: selection)
      }.value
      return Timeline(entries: entries, policy: next.map(TimelineReloadPolicy.after) ?? .never)
    }
    return provider.timeline(size, choices: selection)
  }

  #if os(watchOS)
    func recommendations() -> [AppIntentRecommendation<Choices>] {
      [AppIntentRecommendation(intent: Choices(), description: kind)]
    }
  #endif
}
