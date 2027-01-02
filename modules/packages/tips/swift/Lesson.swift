import ExactAppModules
import SwiftUI
import TipKit

struct Lesson: Tip, Equatable {
  let id: String
  let heading: String
  let detail: String
  let symbol: String
  let primary: String
  let secondary: String

  var title: Text { Text(verbatim: heading) }
  var message: Text? { detail.isEmpty ? nil : Text(verbatim: detail) }
  var image: Image? { symbol.isEmpty ? nil : Image(systemName: symbol) }
  var actions: [Action] {
    if !primary.isEmpty { Action(id: "primary") { Text(verbatim: primary) } }
    if !secondary.isEmpty { Action(id: "secondary") { Text(verbatim: secondary) } }
  }
}

final class ExactTipsModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [InlineTip.tag: InlineTip.factory { _, events in InlineTip(events: events) }]
  }

  required init(context: ExactModuleContext) {
    super.init(context: context)
    do {
      try Tips.configure()
    } catch {
      NSLog("Tips.configure() failed: %@", String(describing: error))
    }
  }
}

final class InlineTip: ExactTips_InlineTip {
  private let slot = TipSlot()
  private var observation: Task<Void, Never>?
  private var retired: String?
  private var lesson: Lesson?
  private var lastSize: CGSize?
  override var view: ExactNativeView { slot }

  override func update(_ props: Props) {
    guard retired != props.lesson else { return }
    retired = nil
    let tip = Lesson(
      id: props.lesson, heading: props.heading, detail: props.detail ?? "",
      symbol: props.symbol ?? "", primary: props.primary ?? "", secondary: props.secondary ?? "")
    guard props.done == true || tip != lesson else { return }
    observation?.cancel()
    observation = nil
    lesson = nil
    slot.measured = { [weak self] size in
      guard let self, lastSize != size else { return }
      lastSize = size
      events.intrinsicSize(size)
    }
    guard props.done != true, !tip.heading.isEmpty else {
      slot.clear()
      if props.done == true {
        retired = tip.id
        tip.invalidate(reason: .actionPerformed)
      }
      return
    }
    lesson = tip
    observation = Task { [weak self] in
      for await status in tip.statusUpdates {
        guard !Task.isCancelled, let self else { return }
        switch status {
        case .available:
          slot.show(tip) { [weak self] action in self?.choose(action, for: tip) }
        case .pending:
          slot.clear()
        case .invalidated:
          retire(tip)
          try? emitDismissed()
          return
        @unknown default: return
        }
      }
    }
  }

  func choose(_ action: String, for tip: Lesson) {
    guard lesson == tip, tip.shouldDisplay else { return }
    retire(tip)
    tip.invalidate(reason: .actionPerformed)
    if action == "primary" {
      try? emitChoosePrimary()
    } else {
      try? emitChooseSecondary()
    }
  }

  override func destroy() {
    stop()
    retired = nil
  }

  private func retire(_ tip: Lesson) {
    retired = tip.id
    stop()
  }

  private func stop() {
    observation?.cancel()
    observation = nil
    lesson = nil
    slot.clear()
    slot.measured = nil
  }
}
