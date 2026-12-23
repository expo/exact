import AppKit

struct MacComposition {
  @inline(__always) func focus(_ field: any MacTextDraft, _ editor: NSTextView?) {}
  @inline(__always) func stop() {}
  @inline(__always) func take(_ value: @autoclosure () -> String) -> (() -> Void)? { nil }
}
