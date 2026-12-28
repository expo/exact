// The engine sends the target and the opener's mount together in one acknowledged batch.
struct MacPickerCommand {
  private var target: UInt32?
  private var opener: UInt32?

  @MainActor mutating func consume(_ host: SessionView, _ kind: UInt32, _ arg: UInt32) -> Bool {
    switch kind {
    case 107:
      target = arg
      opener = nil
    case 108:
      opener = arg
    case 109:
      defer {
        target = nil
        opener = nil
      }
      guard !host.retired, let target, let opener, let input = host.views[target] as? MacFilePicker,
        input.window === macInputWindow(host)
      else { return true }
      var focus = MacPickerFocus(id: opener, generation: arg)
      if let menu = objc_getAssociatedObject(host, PickerMenu.key) as? PickerMenu,
        menu.item == focus
      {
        focus = menu.button
      }
      input.open(focus)
    default:
      return false
    }
    return true
  }
}

struct MacPickerFocus: Equatable {
  var id: UInt32?
  var generation: UInt32 = 0

  @MainActor func restore(_ host: SessionView?) {
    guard let id, let host, !host.retired, let snapshot = host.snapshot,
      snapshot.acceptsTarget(id, generation: generation)
    else { return }
    host.focusMacNodeById(id, notifyEngine: true)
  }
}

// A context menu item disappears before the panel opens.
@MainActor private final class PickerMenu {
  static let key = unsafeBitCast(PickerMenu.self, to: UnsafeRawPointer.self)
  let item: MacPickerFocus
  let button: MacPickerFocus

  init(item: MacPickerFocus, button: MacPickerFocus) {
    self.item = item
    self.button = button
  }
}

@MainActor func rememberPickerMenu(
  _ host: SessionView?, _ item: UInt32, _ owner: UInt32, _ generation: UInt32
) {
  guard let host, let node = host.snapshot?.node(item) else { return }
  let menu = PickerMenu(
    item: MacPickerFocus(id: item, generation: node.generation),
    button: MacPickerFocus(id: owner, generation: generation))
  objc_setAssociatedObject(host, PickerMenu.key, menu, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}
