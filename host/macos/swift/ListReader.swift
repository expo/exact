import AppKit

extension SceneScrollView: MacResizeReader {
  func captureReader() -> (() -> Void)? {
    let clip = contentView
    let rows = readingRows
    guard rows > 0, !isLiveScrolling, !isHiddenOrHasHiddenAncestor,
      clip.scrollPosition.y > 0, leavesMeasuredEnd(at: clip.scrollPosition.y),
      let host, let snapshot = host.snapshot, !snapshot.inert(nodeId)
    else { return nil }

    // Prefer the first visible label near the horizontal centre. A nested scroll
    // view keeps its own reading position.
    let port = clip.bounds
    var best: (id: UInt32, text: MacTextRaster, rank: (CGFloat, CGFloat))?
    func visit(_ parent: UInt32) {
      for id in snapshot.children(parent) {
        guard let view = host.views[id] else {
          visit(id)
          continue
        }
        guard !view.isHidden, !(view is NSScrollView) else { continue }
        let box = view.convert(view.bounds, to: clip)
        guard box.intersects(port) else { continue }
        guard let text = view as? MacTextRaster else {
          visit(id)
          continue
        }
        let rank = (max(port.minY, box.minY), max(0, box.minX - port.midX, port.midX - box.maxX))
        if let best, best.rank <= rank { continue }
        best = (id, text, rank)
      }
    }
    visit(nodeId)
    guard let (id, text, _) = best, let generation = snapshot.node(id)?.generation,
      let value = text.accessibilityValue() as? String, !value.isEmpty
    else { return nil }
    let point = text.convert(CGPoint(x: port.midX, y: port.minY), from: clip)
    let line = text.readingLine(at: point)
    func position() -> CGFloat? {
      guard let y = line() else { return nil }
      return text.convert(CGPoint(x: 0, y: y), to: clip).y - clip.bounds.minY
    }
    guard let original = position() else { return nil }
    return {
      guard !self.isLiveScrolling, self.readingRows == rows, !snapshot.inert(self.nodeId),
        host.views[id] === text, snapshot.node(id)?.generation == generation,
        text.isDescendant(of: clip), !text.isHiddenOrHasHiddenAncestor,
        let current = text.accessibilityValue() as? String, macSameUTF8(current, value),
        let after = position(), abs(after - original) > clip.scrollPixel / 2
      else { return }
      self.moveReadingRow(y: clip.scrollPosition.y + after - original)
      host.enqueueMacScroll(self, allowQuiet: false, interactive: false)
    }
  }
}
