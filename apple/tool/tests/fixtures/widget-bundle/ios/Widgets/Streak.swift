import SwiftUI
import WidgetKit

/// Counts the days of reading. A day of reading ends at four in the morning.
struct Streak: Widget {
  struct Entry: TimelineEntry {
    let date: Date
    let days: Int
  }

  struct Provider: TimelineProvider {
    func placeholder(in context: Context) -> Entry { Entry(date: .now, days: 1) }
    func getSnapshot(in context: Context, completion: @escaping (Entry) -> Void) {
      completion(Entry(date: .now, days: 1))
    }
    func getTimeline(in context: Context, completion: @escaping (Timeline<Entry>) -> Void) {
      let four = DateComponents(hour: 4)
      let next = Calendar.current.nextDate(after: .now, matching: four, matchingPolicy: .nextTime)
      let entries = [Entry(date: .now, days: 1)] + (next.map { [Entry(date: $0, days: 2)] } ?? [])
      completion(Timeline(entries: entries, policy: .atEnd))
    }
  }

  var body: some WidgetConfiguration {
    StaticConfiguration(kind: "streak", provider: Provider()) { entry in
      Text("^[\(entry.days) day](inflect: true)").font(.headline)
        .containerBackground(.background, for: .widget)
    }
    .configurationDisplayName("Streak")
    .supportedFamilies([.systemSmall])
  }
}
