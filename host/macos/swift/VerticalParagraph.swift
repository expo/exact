import AppKit

func drawsColumns(_ label: MacLabel) -> Bool { label.decoration & 4 != 0 }

func drawColumns(
  _ label: MacLabel, _ text: NSAttributedString, _ rect: CGRect, _ ctx: CGContext
) {
  let layout = macColumns(text, label.font, label.lineHeight, label.clips ? .infinity : rect.height)
  let flush: CGFloat = label.alignment == .center ? 0.5 : (label.alignment == .right ? 1 : 0)
  layout.draw(ctx, in: rect, flush: flush)
}
