import UIKit

/// The title of a Back control whose route says `navigationBackDisplay="text"`.
@MainActor func barBackTitle(_ host: SessionView, _ id: UInt32) -> String? {
  guard let row: ExactSceneChromeItem = host.snapshot?.row(id, .chromeitem),
    row.flags & 1 << 20 != 0
  else { return nil }
  return decodeChromeItemSpec(host.chromeSideText(.chromeitem, id)).0
}
