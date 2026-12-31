import SwiftUI

struct WidgetProgress: Sendable {
  let fraction: Double

  init(_ value: UInt32) {
    fraction = min(1, Double(value) / 1_000_000)
  }

  @MainActor @ViewBuilder func draw(_ item: WidgetItem) -> some View {
    let side = item.frame.width
    if side > 0, side == item.frame.height, let paint = item.paint,
      paint.radii.allSatisfy({ $0.width == $0.height && $0.width >= side / 2 })
    {
      Gauge(value: fraction) { EmptyView() }
        .gaugeStyle(.accessoryCircularCapacity)
    } else {
      ProgressView(value: fraction)
    }
  }
}
