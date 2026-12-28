// AppKit can defer the paint that starts the fill until after placement.
@MainActor private let fillGroupKey = unsafeBitCast(MotionGroup.self, to: UnsafeRawPointer.self)

@MainActor func bindMotionFill(_ host: SessionView, _ id: UInt32, _ fill: MacBackground) {
  guard let owner = fill.transition else { return }
  objc_setAssociatedObject(
    owner, fillGroupKey, MotionResults.of(host).group(id), .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor func watchMotionFill(_ owner: BackgroundTransition, _ animation: CAAnimation) {
  (objc_getAssociatedObject(owner, fillGroupKey) as? MotionGroup)?.watch(animation)
}
