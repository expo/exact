import ExactAppModules

final class CardModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [GlassCard.tag: GlassCard.factory { _, events in GlassCard(events: events) }]
  }
}

final class GlassCard: LocalCard_GlassCard {
  private let card = Card()
  override var view: ExactNativeView { card }
  override func update(_ props: Props) { card.title = props.title }
  override func slotChange(_ assigned: [ExactSlotted]) {
    precondition(!card.title.isEmpty)
    precondition(assigned.map(\.id) != card.children.map(\.id))
    card.children = assigned
  }
}
