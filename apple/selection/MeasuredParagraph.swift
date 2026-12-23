import UIKit

@MainActor func paragraphType(_ host: SessionView, _ base: UIView.Type) -> UIView.Type {
  base == GlyphTextView.self ? MeasuredParagraph.self : SelectableParagraph.self
}

private final class MeasuredParagraph: SelectableParagraph, NSTextLayoutManagerDelegate {
  private var starts = Set<Int>()

  override func measuredStyle(_ host: SessionView, _ id: UInt32) -> (font: UIFont, height: CGFloat)?
  {
    guard let session = host.session, let snapshot = host.snapshot else { return nil }
    let wire = stringBytes {
      exact_snapshot_side_text(snapshot.raw, SceneTable.glyphlines.rawValue, UInt64(id), $0)
    }
    guard let document = ExglWire.decodeWire(wire), let line = document.lines.first,
      let run = document.lines.lazy.flatMap(\.runs).first,
      let face = exact_session_font_ref(session, run.faceIndex, run.sizeBits)
    else { return nil }
    host.ensureTier2EnvironmentObserver()
    // Glyph clusters use UTF-8 offsets. TextKit asks about UTF-16 positions.
    // Keep soft breaks out of the string so selection and Copy use the original text.
    let text = document.sourceText
    let bytes = text.utf8
    let breaks = Set(
      document.lines.dropFirst().compactMap { line -> Int? in
        guard let start = line.runs.lazy.flatMap(\.sourceStarts).min(),
          let index = bytes.index(bytes.startIndex, offsetBy: start, limitedBy: bytes.endIndex)
        else { return nil }
        return index.utf16Offset(in: text)
      })
    if starts != breaks {
      starts = breaks
      if let manager = textLayoutManager {
        manager.delegate = self
        manager.invalidateLayout(for: manager.documentRange)
      }
    }
    return (Unmanaged<UIFont>.fromOpaque(face).takeUnretainedValue(), line.height)
  }

  func textLayoutManager(
    _ manager: NSTextLayoutManager, shouldBreakLineBefore location: NSTextLocation,
    hyphenating: Bool
  ) -> Bool {
    starts.contains(manager.offset(from: manager.documentRange.location, to: location))
  }
}
