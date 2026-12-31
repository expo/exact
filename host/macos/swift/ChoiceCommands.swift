import AppKit

extension MacKeyGroups {
  static func choiceEvent(_ event: NSEvent) -> Bool {
    event.modifierFlags.isDisjoint(with: [.control, .option, .command])
      && event.characters?.count == 1 && event.keyCode != 48
  }

  static func choiceCommand(
    _ event: NSEvent, _ host: SessionView, _ scene: Snapshot, _ group: FocusGroup, _ stop: FocusStop
  ) -> Bool {
    guard choiceEvent(event), let chars = event.characters else { return false }
    let (name, _) = macKeyCodeToW3C(event.keyCode)
    let input = name == " " ? "Space" : name ?? chars
    if event.modifierFlags.contains(.shift) && input.count != 1 { return false }
    return choiceMove(
      host, scene, group, stop, input, event.timestamp, repeating: event.isARepeat,
      focus: { focus($0, host) }, press: { _ = host.performAccessiblePress(stop.id) })
  }
}
