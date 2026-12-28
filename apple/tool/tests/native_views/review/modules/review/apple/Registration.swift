import ExactAppModules
import Foundation

final class ReviewModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [ReviewUndo.tag: ReviewUndo.factory { _, events in ReviewUndo(events: events) }]
  }
}

final class ReviewUndo: LocalReview_ReviewUndo {
  private lazy var button = ReviewButton()
  private weak var manager: UndoManager?
  private var current: Props?
  private var consumed: String?
  override var view: ExactNativeView { button }

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    button.owner = self
  }

  override func update(_ props: Props) {
    if props.token != current?.token || !props.available { consumed = nil }
    if props.token != current?.token || props.actionName != current?.actionName { withdraw() }
    current = props
    button.labelAction(props.actionName)
    attach()
  }

  private func withdraw() {
    manager?.removeAllActions(withTarget: self)
    manager = nil
  }

  func attach() {
    let next = button.window?.undoManager
    if next !== manager { withdraw() }
    guard let props = current, props.available, consumed != props.token else {
      button.isEnabled = false
      withdraw()
      return
    }
    button.isEnabled = true
    guard let next, manager == nil else { return }
    manager = next
    next.registerUndo(withTarget: self) { owner in
      MainActor.assumeIsolated {
        owner.request(props.token, fromManager: true)
      }
    }
    next.setActionName(props.actionName)
  }

  func request(_ token: String, fromManager: Bool = false) {
    guard let current, current.available, current.token == token, consumed != token,
      button.window != nil
    else { return }
    consumed = token
    button.isEnabled = false
    if fromManager { manager = nil } else { withdraw() }
    try? emitRequested(token)
  }

  @objc func press() {
    if let current { request(current.token) }
  }

  override func destroy() {
    current = nil
    button.owner = nil
    withdraw()
  }
}
