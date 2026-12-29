// The paragraph check sends a native event. An app that listens to none does not link
// `NativeInput.swift`, and that check cannot run there.
struct NativeTarget {}

extension Snapshot {
  func nativeTarget(_ id: UInt32) -> NativeTarget? { nil }
}

extension SessionView {
  func nativeInput(
    _ input: NativeTarget, _ kind: SceneNativeEvent, request: UInt64, value: String
  ) -> Bool { false }
}
