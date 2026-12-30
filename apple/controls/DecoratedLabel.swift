import UIKit

@MainActor func labelHighlights(_ host: SessionView, _ id: UInt32)
  -> ((NSAttributedString) -> NSAttributedString)?
{
  guard let scene = host.snapshot else { return nil }
  let wire = stringBytes {
    exact_snapshot_side_text(scene.raw, SceneTable.fielddecorations.rawValue, UInt64(id), $0)
  }
  guard !wire.isEmpty else { return nil }
  guard let spans = fieldSpans(wire) else {
    host.refuse("Invalid decoration spans")
    return nil
  }
  return { source in
    let painted = NSMutableAttributedString(attributedString: source)
    painted.paintSpans(spans, controlColour)
    return painted
  }
}
