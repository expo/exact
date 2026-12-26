// What WidgetKit asks for each declared widget (LLP 1126.000 D2).
import SwiftUI
import WidgetKit

struct WidgetEntry: TimelineEntry {
  let date: Date
  let kind, app: String
  let size: CGSize
  /// Without a plan the widget shows the app's name.
  let plan: Data?
}

struct WidgetProvider: TimelineProvider {
  let kind: String

  private func entry(_ context: Context, preview: Bool) -> WidgetEntry {
    let bundle = Bundle.main
    let app = bundle.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String
    let plan = preview ? bundle.url(forResource: kind, withExtension: "plan") : nil
    return WidgetEntry(
      date: Date(), kind: kind, app: app ?? "", size: context.displaySize,
      plan: plan.flatMap { try? Data(contentsOf: $0) })
  }

  func placeholder(in context: Context) -> WidgetEntry { entry(context, preview: true) }

  /// The gallery shows the values of `preview`.
  func getSnapshot(in context: Context, completion: @escaping (WidgetEntry) -> Void) {
    completion(entry(context, preview: true))
  }

  /// A placed widget never shows the values of `preview` as the person's own.
  func getTimeline(in context: Context, completion: @escaping (Timeline<WidgetEntry>) -> Void) {
    completion(Timeline(entries: [entry(context, preview: false)], policy: .never))
  }
}

extension WidgetConfiguration {
  func declared(_ title: String, _ description: String, _ families: [WidgetFamily])
    -> some WidgetConfiguration
  {
    configurationDisplayName(title).description(description).supportedFamilies(families)
      .contentMarginsDisabled()
  }
}
