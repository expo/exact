struct MacInspectorReader {
  func beforeLayout(_ scroll: SceneScrollView) {}
  func beforeResize(_ scroll: SceneScrollView) -> CGFloat? { nil }
  func recover(_ scroll: SceneScrollView) -> CGFloat? { nil }
  func afterResize(_ clip: NSClipView) {}
}
