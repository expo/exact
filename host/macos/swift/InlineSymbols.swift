import AppKit

@MainActor func laySymbols(_ view: SceneTextView) {
  guard let label = view.label, label.runs.joined != nil else { return }
  laySymbols(view, view.readerText(label)) { key, id, _ in
    view.inlineHits.layout(view, key).compactMap { $0.1 == id ? $0.0 : nil }
  }
}
