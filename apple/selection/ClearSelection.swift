import UIKit

@MainActor func clearDocumentSelection(_ host: SessionView) {
  clearGroupSelection(host)
  clearParagraphSelections(host)
  clearGlyphSelections(host)
}

// Each reader supplies its own overload.
@inline(__always) private func clearGroupSelection(_: some UIView) {}
@inline(__always) private func clearParagraphSelections(_: some UIView) {}
@inline(__always) private func clearGlyphSelections(_: some UIView) {}
