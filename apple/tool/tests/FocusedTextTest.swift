@MainActor class ExactModule {
  func destroy() {}
}
struct CallContext {}
struct LocalDesktopAccessibility_FocusedTextContextStreamInput { let functionKey: Int64 }
struct FocusedTextContext: Sendable {
  let presses: Int64
  let reason, app, control, role: String
  let editable: Bool
  let selectionLength: Int64
  let prefix: String
}

// Only one press runs at a time. The test waits for its reply before changing the editor.
private final class Editor: @unchecked Sendable {
  let processIdentifier = getpid()
  let bundleIdentifier: String? = "example.editor"
  let isActive = true
  let pointer = AXUIElementCreateApplication(90000)
  var focus = AXUIElementCreateApplication(getpid())
  var trusted = true
  var secure = false
  var enabled = true
  var subrole = AXError.noValue
  var selection = CFRange(location: 33, length: 2)
  let text = Array(("😀" + String(repeating: "a", count: 31) + "🍵").utf16)
  var reads = 0
  var afterRead: @Sendable () -> Void = {}
}

private let fixture = TaskLocal<Editor?>(wrappedValue: nil)
private var editor: Editor { fixture.get()! }
private struct NSWorkspace {
  static let shared = Self()
  var frontmostApplication: Editor? { editor }
}
private func AXIsProcessTrusted() -> Bool { editor.trusted }
private func IsSecureEventInputEnabled() -> Bool { editor.secure }

private func AXUIElementCopyAttributeValue(
  _ field: AXUIElement, _ name: CFString, _ result: inout CFTypeRef?
) -> AXError {
  switch name as String {
  case "AXFrontmost", "AXFocused": result = kCFBooleanTrue
  case "AXFocusedUIElement": result = editor.focus
  case "AXEnabled": result = NSNumber(value: editor.enabled)
  case "AXRole": result = "AXTextField" as CFString
  case "AXSubrole":
    if editor.subrole != .success { return editor.subrole }
    result = "AXSecureTextField" as CFString
  case "AXSelectedTextRange": result = AXValueCreate(.cfRange, &editor.selection)
  case "AXNumberOfCharacters": result = NSNumber(value: editor.text.count)
  default: fatalError("unexpected read of \(name)")
  }
  return .success
}

private func AXUIElementGetPid(_ field: AXUIElement, _ owner: inout pid_t) -> AXError {
  owner = getpid()
  return .success
}

private func AXUIElementIsAttributeSettable(
  _ field: AXUIElement, _ name: CFString, _ value: inout DarwinBoolean
) -> AXError {
  precondition(name as String == "AXSelectedText")
  value = true
  return .success
}

private func AXUIElementCopyParameterizedAttributeValue(
  _ field: AXUIElement, _ name: CFString, _ parameter: AXValue, _ result: inout CFTypeRef?
) -> AXError {
  precondition(field == editor.focus && field != editor.pointer)
  precondition(name as String == "AXStringForRange")
  var range = CFRange()
  precondition(AXValueGetValue(parameter, .cfRange, &range))
  precondition(range.length == 32 && range.location == 1)
  result = editor.text.withUnsafeBufferPointer {
    CFStringCreateWithCharacters(nil, $0.baseAddress! + range.location, range.length)
  }
  editor.reads += 1
  editor.afterRead()
  return .success
}

@main struct Main {
  @MainActor static func main() async {
    alarm(10)
    await fixture.withValue(Editor()) {
      let (stream, output) = AsyncStream<FocusedTextContext>.makeStream()
      let key = Shortcut(output)
      var events = stream.makeAsyncIterator()
      @MainActor func press() async -> FocusedTextContext {
        key.edge(true)
        key.edge(true)
        key.edge(false)
        return await events.next(isolation: #isolation)!
      }
      let first = await press()
      precondition(first.presses == 1 && first.app == "example.editor" && first.editable)
      precondition(first.role == "AXTextField" && !first.control.isEmpty)
      precondition(first.prefix == String(repeating: "a", count: 31) && first.selectionLength == 2)
      editor.selection = CFRange(location: 0, length: 0)
      editor.enabled = false
      let start = await press()
      precondition(start.presses == 2 && start.prefix.isEmpty && start.control == first.control)
      precondition(!start.editable)
      editor.enabled = true
      @MainActor func refused() async {
        let result = await press()
        precondition(result.app.isEmpty && result.control.isEmpty && result.prefix.isEmpty)
        precondition(!result.reason.isEmpty && !result.editable && result.selectionLength == 0)
      }
      editor.selection = CFRange(location: 33, length: Int.max)
      await refused()
      editor.selection.length = 2
      editor.trusted = false
      await refused()
      editor.trusted = true
      editor.secure = true
      await refused()
      editor.secure = false
      editor.subrole = .success
      await refused()
      editor.subrole = .cannotComplete
      await refused()
      precondition(editor.reads == 1)
      editor.subrole = .noValue
      editor.afterRead = { editor.trusted = false }
      await refused()
      editor.trusted = true
      editor.afterRead = { editor.selection.length = 0 }
      await refused()
      editor.afterRead = { editor.focus = editor.pointer }
      await refused()
      precondition(editor.reads == 4)
      key.stop()
      let closed = await events.next(isolation: #isolation)
      precondition(closed == nil)
    }
  }
}
