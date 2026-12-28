import ExactAppModules
import SwiftUI
import TipKit

struct Lesson: Tip {
  let id: String
  var title: Text { Text("Start your collection") }
  var actions: [Action] {
    Action(id: "browse") { Text("Browse decks") }
  }
}

final class InlineTipModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [InlineTip.tag: InlineTip.factory { _, events in InlineTip(events: events) }]
  }

  required init(context: ExactModuleContext) {
    super.init(context: context)
    try? Tips.configure()
  }
}

final class InlineTip: LocalInlineTip_InlineTip {
  private let slot = TipSlot()
  private var observation: Task<Void, Never>?
  private var lesson: Lesson?
  override var view: ExactNativeView { slot }

  override func update(_ props: Props) {
    guard props.lesson != lesson?.id else { return }
    destroy()
    let tip = Lesson(id: props.lesson)
    lesson = tip
    slot.measured = { [weak self] size in self?.events.intrinsicSize(size) }
    observation = Task { [weak self] in
      for await status in tip.statusUpdates {
        guard !Task.isCancelled, let self else { return }
        switch status {
        case .available:
          slot.show(tip) { [weak self] in self?.browse(tip) }
        case .pending:
          slot.clear()
        case .invalidated:
          finish(browsing: false)
          return
        @unknown default: return
        }
      }
    }
  }

  func browse(_ tip: Lesson) {
    guard lesson?.id == tip.id, observation != nil, tip.shouldDisplay else { return }
    finish(browsing: true)
  }

  private func finish(browsing: Bool) {
    guard let lesson, observation != nil else { return }
    observation?.cancel()
    observation = nil
    slot.clear()
    if browsing {
      lesson.invalidate(reason: .actionPerformed)
      try? emitBrowse()
    } else {
      try? emitDismissed()
    }
  }

  override func destroy() {
    observation?.cancel()
    observation = nil
    lesson = nil
    slot.measured = nil
    slot.clear()
  }
}
