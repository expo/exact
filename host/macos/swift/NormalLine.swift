import AppKit

/// The style and baseline offset that give each line of a TextKit view the box of `font`. TextKit
/// adds the line gap to a line with a fixed height, so its view leaves the gap out.
func normalLine(_ font: NSFont) -> (height: CGFloat, offset: CGFloat)? {
  normalBox(font as CTFont).map { ($0.above + $0.below, $0.below + font.descender) }
}

@MainActor func omitsLineGap(_ view: NSTextView, _ omits: Bool) {
  guard let layout = view.textLayoutManager, layout.usesFontLeading == omits else { return }
  layout.usesFontLeading = !omits
}
