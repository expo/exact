// What WidgetKit asks for each declared widget (LLP 1126.000 D2).
import SwiftUI
import WidgetKit

struct WidgetEntry: TimelineEntry {
  let date: Date
  let kind, app: String
  let size: CGSize
  /// Without a plan the widget shows the app's name.
  let plan: Data?
  /// One entry that the app saved, or nil for the values of `preview`.
  var props: String?
  var choices = WidgetSelection()
}

/// The App Group in which the app saves what its widgets show.
func widgetFolder() -> URL? {
  #if os(macOS)
    guard let group = macWidgetGroup else { return nil }
  #else
    guard let id = Bundle.main.bundleIdentifier else { return nil }
    let group = "group.\(id)"
  #endif
  return FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)
}

struct WidgetProvider: TimelineProvider {
  let kind: String

  private func entry(
    _ size: CGSize, plan: Bool
  ) -> WidgetEntry {
    let bundle = Bundle.main
    let app =
      bundle.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String
      ?? bundle.object(forInfoDictionaryKey: "CFBundleName") as? String
    let file = plan ? bundle.url(forResource: kind, withExtension: "plan") : nil
    return WidgetEntry(
      date: Date(), kind: kind, app: app ?? "", size: size,
      plan: file.flatMap { try? Data(contentsOf: $0) })
  }

  private func entries(_ size: CGSize, at now: Date) -> [WidgetEntry] {
    let text: String? =
      if refreshes {
        refreshWidget(kind, at: now) ?? saved()
      } else {
        saved()
      }
    let plan = entry(size, plan: true)
    let entries = (text ?? "").split(separator: "\n").compactMap { line -> WidgetEntry? in
      let parts = line.split(separator: " ", maxSplits: 1)
      guard parts.count == 2, let date = Double(parts[0]) else { return nil }
      return WidgetEntry(
        date: Date(timeIntervalSince1970: date / 1000), kind: kind, app: plan.app, size: plan.size,
        plan: plan.plan, props: String(parts[1]))
    }
    guard let due = entries.lastIndex(where: { $0.date <= now }) else {
      return [entry(size, plan: false)] + entries
    }
    return Array(entries[due...])
  }

  /// A published value changes when the app requests a reload. A standalone or compiled
  /// refresh needs a new request once its last entry is on screen.
  var refreshes: Bool {
    Bundle.main.url(forResource: kind, withExtension: "refresh") != nil
  }

  func timelineData(_ size: CGSize, choices: WidgetSelection = WidgetSelection()) -> (
    [WidgetEntry], Date?
  ) {
    let now = Date()
    var entries = entries(size, at: now)
    for index in entries.indices { entries[index].choices = choices }
    let next = max(entries.last?.date ?? now, now.addingTimeInterval(15 * 60))
    return (entries, refreshes ? next : nil)
  }

  func timeline(_ size: CGSize, choices: WidgetSelection = WidgetSelection()) -> Timeline<
    WidgetEntry
  > {
    let (entries, next) = timelineData(size, choices: choices)
    return Timeline(entries: entries, policy: next.map(TimelineReloadPolicy.after) ?? .never)
  }

  func timeline(_ context: Context, choices: WidgetSelection = WidgetSelection()) -> Timeline<
    WidgetEntry
  > {
    timeline(context.displaySize, choices: choices)
  }

  private func saved() -> String? {
    try? widgetFolder().map {
      try String(contentsOf: $0.appendingPathComponent("\(kind).values"), encoding: .utf8)
    }
  }

  func placeholder(in context: Context) -> WidgetEntry { entry(context.displaySize, plan: true) }

  /// The gallery shows the values of `preview`. A placed widget never does.
  func snapshot(_ size: CGSize, isPreview: Bool) -> WidgetEntry {
    isPreview ? entry(size, plan: true) : entries(size, at: Date())[0]
  }

  func snapshot(_ context: Context) -> WidgetEntry {
    snapshot(context.displaySize, isPreview: context.isPreview)
  }

  func getSnapshot(in context: Context, completion: @escaping (WidgetEntry) -> Void) {
    let size = context.displaySize
    let preview = context.isPreview
    if !preview && refreshes {
      DispatchQueue.global(qos: .userInitiated).async {
        completion(self.snapshot(size, isPreview: false))
      }
    } else {
      completion(snapshot(size, isPreview: preview))
    }
  }

  func getTimeline(in context: Context, completion: @escaping (Timeline<WidgetEntry>) -> Void) {
    let size = context.displaySize
    if refreshes {
      DispatchQueue.global(qos: .userInitiated).async {
        completion(self.timeline(size))
      }
    } else {
      completion(timeline(size))
    }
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
