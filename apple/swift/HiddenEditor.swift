import UIKit

/// UIKit leaves the keyboard with an editor whose section closes, and people would type into
/// text that they cannot see.
@MainActor func resignHiddenEditor(
  _ host: SessionView, _ snapshot: Snapshot, _ touched: Set<UInt32>
) {
  guard let window = host.window, touched.contains(where: { snapshot.displayNone($0) }),
    let input = KeyboardHost.firstResponder(in: window), KeyboardHost.owns(input, in: host)
  else { return }
  var node = UInt32(exactly: input.tag)
  while let id = node, !snapshot.displayNone(id) { node = UInt32(exactly: snapshot.parent(id)) }
  if node != nil { input.resignFirstResponder() }
}
