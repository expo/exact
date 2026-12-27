struct MacScrollDrag {
  @inline(__always) static func wheel(_: SceneScrollView, _: NSEvent) {}
  @inline(__always) static func arm(_: SceneScrollView) {}
  @discardableResult @inline(__always) static func moved(_: SceneScrollView) -> Bool { false }
  @inline(__always) static func finish(_: SceneScrollView, cancelled: Bool = false) {}
}
