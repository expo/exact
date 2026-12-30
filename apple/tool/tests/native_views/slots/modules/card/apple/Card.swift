import ExactAppModules

final class CardModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [
      GlassCard.tag: ExactNativeFactory(for: self) { _, props, events in
        let instance = GlassCard(events: events)
        try instance.setProps(props)
        return instance
      }
    ]
  }
}

final class GlassCard: LocalCard_GlassCard {
  private let card = Card()
  override var view: ExactNativeView { card }
  override func update(_ props: Props) throws {
    #if os(iOS)
      // UIKit must reconnect both children when it recreates this instance.
      if (card.title == "Total 0" && props.title == "Total 1")
        || (card.title == "Placed" && props.title == "Waiting")
      {
        throw Recreate()
      }
    #endif
    card.title = props.title
  }
  private struct Recreate: Error {}
  override func slotChange(_ assigned: [ExactSlotted]) {
    precondition(!card.title.isEmpty)
    precondition(card.children.isEmpty || assigned.map(\.id) != card.children.map(\.id))
    card.children = assigned
  }
}
