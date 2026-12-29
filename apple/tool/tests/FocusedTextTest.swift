@MainActor class ExactModule {
  func destroy() {}
}
struct CallContext {}
struct LocalDesktopAccessibility_DictateHereStreamInput { let functionKey: Int64 }
struct LocalDesktopAccessibility_InsertDictatedTextArgs { let recording, text: String }
struct LocalDesktopAccessibility_DispatchShortcutArgs { let recording, keys: String }
struct DictationTarget: Sendable { let recording, app, reason: String }
struct LocalDesktopAccessibility_MenuCommandsStreamInput { let functionKey: Int64 }
struct LocalDesktopAccessibility_InvokeMenuCommandArgs { let choice: String }
struct MenuReading: Sendable {
  let app, reason: String
  let commands: [MenuCommand]
  let omitted: Int64
}
struct MenuCommand: Sendable {
  let choice, path: String
  let enabled: Bool
  let shortcut: String
}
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
  @MainActor init() {}
  let processIdentifier = getpid()
  let bundleIdentifier: String? = "example.editor"
  @MainActor var isActive = true
  var shifted = true
  var extra = false
  var emptyMenu = false
  var extraEnabled = false
  var extraTitle = "Export as PDF"
  var branches = 1
  var leafReads = 0
  var failAfterAttach = false
  let pointer = AXUIElementCreateApplication(90000)
  var focus = AXUIElementCreateApplication(getpid())
  var trusted = true
  var secure = false
  var enabled = true
  var role = "AXTextField"
  var subrole = AXError.noValue
  var selection = CFRange(location: 33, length: 2)
  var text = Array(("😀" + String(repeating: "a", count: 31) + "🍵").utf16)
  @MainActor var handlers = [EventHandlerRef: EventHandlerUPP]()
  @MainActor var escape: EventHotKeyID?
  @MainActor var key: EventHotKeyID?
  @MainActor var busy = false
  @MainActor var removed: (() -> Void)?
  var reads = 0
  var menuReads = 0
  let nodes = (0...18).map { AXUIElementCreateApplication(pid_t(90010 + $0)) }
  var depth = 2
  var leaves = 1
  var incomplete = false
  var actions = 0
  var events = [Bool]()
  var letterCode: UInt16 = 42
  var writes = [String]()
  var observer: AXObserver?
  var notify: AXObserverCallback?
  var watched = Set<String>()
  @MainActor var area: NSTextView?
  var observable = true
  var keyChar: String?
  var leaf: Int { depth * 2 - 1 }
  var afterRead: @Sendable () -> Void = {}
}

private let fixture = TaskLocal<Editor?>(wrappedValue: nil)
private var editor: Editor { fixture.get()! }
@MainActor private enum NSScreen {
  static var main: AppKit.NSScreen? { nil }
  static var screens: [AppKit.NSScreen] { AppKit.NSScreen.screens }
}
private struct NSWorkspace {
  static let shared = Self()
  var frontmostApplication: Editor? { editor }
}
private func AXIsProcessTrusted() -> Bool { editor.trusted }
private func IsSecureEventInputEnabled() -> Bool { editor.secure }

private func AXUIElementGetAttributeValueCount(
  _ node: AXUIElement, _ name: CFString, _ count: inout Int
) -> AXError {
  let i = editor.nodes.firstIndex(of: node)!
  if editor.extra && node == editor.nodes.last {
    count = 0
    return .success
  }
  if editor.emptyMenu && i == 1 {
    count = 0
    return .success
  }
  if i == 0 {
    count = editor.branches
    return .success
  }
  count = i == editor.leaf ? 0 : (i == editor.leaf - 1 ? editor.leaves : 1)
  return .success
}

private func AXUIElementCopyAttributeValues(
  _ node: AXUIElement, _ name: CFString, _ start: Int, _ count: Int, _ raw: inout CFArray?
) -> AXError {
  let i = editor.nodes.firstIndex(of: node)!
  if editor.extra && count == 2 {
    raw = [editor.nodes[i + 1], editor.nodes.last!] as CFArray
    return .success
  }
  raw = Array(repeating: editor.nodes[i + 1], count: editor.incomplete ? 0 : count) as CFArray
  return .success
}

private func AXUIElementCopyAttributeValue(
  _ field: AXUIElement, _ name: CFString, _ result: inout CFTypeRef?
) -> AXError {
  if field == editor.nodes.last && editor.extra {
    switch name as String {
    case "AXRole": result = "AXMenuItem" as CFString
    case "AXTitle": result = editor.extraTitle as CFString
    case "AXEnabled": result = NSNumber(value: editor.extraEnabled)
    default: return .noValue
    }
    return .success
  }
  if let i = editor.nodes.firstIndex(of: field) {
    switch name as String {
    case "AXRole":
      if i == editor.leaf { editor.leafReads += 1 }
      result =
        (i == 0
        ? "AXMenuBar" : i == 1 ? "AXMenuBarItem" : i.isMultiple(of: 2) ? "AXMenu" : "AXMenuItem")
        as CFString
    case "AXTitle": result = (i == editor.leaf ? "Export as PDF" : "File") as CFString
    case "AXEnabled": result = NSNumber(value: i != 1 || editor.enabled)
    case "AXMenuItemCmdChar":
      guard let char = editor.keyChar else { return .noValue }
      result = char as CFString
    case "AXMenuItemCmdModifiers": result = NSNumber(value: 1)
    case "AXMenuItemCmdGlyph", "AXMenuItemCmdVirtualKey": return .noValue
    default: fatalError("unexpected menu attribute")
    }
    return .success
  }
  switch name as String {
  case "AXMenuBar":
    editor.menuReads += 1
    result = editor.nodes[0]
  case "AXFrontmost", "AXFocused": result = kCFBooleanTrue
  case "AXFocusedUIElement": result = editor.focus
  case "AXEnabled": result = NSNumber(value: editor.enabled)
  case "AXRole": result = editor.role as CFString
  case "AXSubrole":
    if editor.subrole != .success { return editor.subrole }
    result = "AXSecureTextField" as CFString
  case "AXSelectedTextRange": result = AXValueCreate(.cfRange, &editor.selection)
  case "AXNumberOfCharacters": result = NSNumber(value: editor.text.count)
  default: fatalError("unexpected read of \(name)")
  }
  return .success
}

// Resolve N away from its usual position so a hard-coded key code fails.
private func UCKeyTranslate(
  _ layout: UnsafePointer<UCKeyboardLayout>, _ key: UInt16, _ action: UInt16, _ modifiers: UInt32,
  _ keyboard: UInt32, _ options: OptionBits, _ state: inout UInt32, _ capacity: Int,
  _ length: inout Int, _ char: inout UniChar
) -> OSStatus {
  precondition(modifiers == UInt32((cmdKey | (editor.shifted ? shiftKey : 0)) >> 8))
  if key == editor.letterCode {
    char = editor.shifted ? 78 : 110
    length = 1
  }
  return noErr
}

private final class CGEvent {
  let down: Bool
  var flags: CGEventFlags = []
  init?(keyboardEventSource: CGEventSource?, virtualKey: CGKeyCode, keyDown: Bool) {
    precondition(virtualKey == editor.letterCode)
    down = keyDown
  }
  func postToPid(_ pid: pid_t) {
    precondition(
      pid == getpid() && flags == (editor.shifted ? [.maskCommand, .maskShift] : .maskCommand))
    editor.events.append(down)
  }
}

private func AXUIElementSetAttributeValue(
  _ field: AXUIElement, _ name: CFString, _ value: CFTypeRef
) -> AXError {
  precondition(field == editor.focus && name as String == "AXSelectedText")
  let inserted = value as! String
  editor.writes.append(inserted)
  let target = editor
  DispatchQueue.main.sync {
    target.area!.setAccessibilitySelectedText(inserted)
  }
  return .success
}

private func AXObserverCreate(
  _ pid: pid_t, _ callback: @escaping AXObserverCallback, _ watch: inout AXObserver?
) -> AXError {
  editor.notify = callback
  return ApplicationServices.AXObserverCreate(pid, callback, &watch)
}

private func AXObserverAddNotification(
  _ observer: AXObserver, _ app: AXUIElement, _ name: CFString, _ data: UnsafeMutableRawPointer?
) -> AXError {
  editor.watched.insert(name as String)
  editor.observer = observer
  if editor.failAfterAttach { editor.enabled = false }
  return editor.observable ? .success : .notificationUnsupported
}

private func AXUIElementPerformAction(_ node: AXUIElement, _ action: CFString) -> AXError {
  precondition(node == editor.nodes[editor.leaf] && action as String == "AXPress")
  editor.actions += 1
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

@MainActor private func InstallEventHandler(
  _ target: EventTargetRef?, _ callback: @escaping EventHandlerUPP, _ count: Int,
  _ events: inout [EventTypeSpec], _ data: UnsafeMutableRawPointer, _ ref: inout EventHandlerRef?
) -> OSStatus {
  precondition(
    count == 2 && events.map { Int($0.eventKind) } == [kEventHotKeyPressed, kEventHotKeyReleased])
  ref = OpaquePointer(data)
  editor.handlers[ref!] = callback
  return noErr
}

@MainActor private func RemoveEventHandler(_ ref: EventHandlerRef) {
  precondition(editor.handlers.removeValue(forKey: ref) != nil)
  editor.removed?()
}

@MainActor private func RegisterEventHotKey(
  _ code: UInt32, _ modifiers: UInt32, _ id: EventHotKeyID, _ target: EventTargetRef?,
  _ options: Int, _ ref: inout EventHotKeyRef?
) -> OSStatus {
  if code == kVK_Escape {
    precondition(modifiers == 0 && editor.escape == nil)
    editor.escape = id
    ref = OpaquePointer(bitPattern: 2)
    return noErr
  }
  precondition(code == kVK_F8 && modifiers == controlKey | shiftKey)
  guard !editor.busy, editor.key == nil else { return OSStatus(eventHotKeyExistsErr) }
  editor.key = id
  ref = OpaquePointer(bitPattern: 1)
  return noErr
}

@MainActor private func UnregisterEventHotKey(_ ref: EventHotKeyRef) {
  if ref == OpaquePointer(bitPattern: 2) {
    precondition(editor.escape != nil)
    editor.escape = nil
    return
  }
  precondition(editor.key != nil)
  editor.key = nil
}

@MainActor private func send(_ kind: Int, wrongKey: Bool = false, escape: Bool = false) {
  precondition(editor.handlers.count == 1)
  let (ref, callback) = editor.handlers.first!
  var id = escape ? editor.escape! : editor.key!
  if wrongKey { id.id &+= 1 }
  var event: EventRef?
  precondition(CreateEvent(nil, OSType(kEventClassKeyboard), UInt32(kind), 0, 0, &event) == noErr)
  defer { ReleaseEvent(event) }
  precondition(
    SetEventParameter(
      event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID),
      MemoryLayout.size(ofValue: id), &id) == noErr)
  let status = callback(nil, event, UnsafeMutableRawPointer(ref))
  precondition(status == (wrongKey ? OSStatus(eventNotHandledErr) : noErr))
}

@main struct Main {
  @MainActor static func main() async {
    alarm(30)
    await fixture.withValue(Editor()) {
      let module = DesktopAccessibilityModule()
      @MainActor func open(_ number: Int64) -> AsyncStream<FocusedTextContext>.Iterator {
        module.focusedTextContext(context: CallContext(), args: .init(functionKey: number))
          .makeAsyncIterator()
      }
      @MainActor func rejected(_ number: Int64) async {
        var attempt = open(number)
        let refusal = await attempt.next(isolation: #isolation)
        let end = await attempt.next(isolation: #isolation)
        precondition(refusal?.reason.contains("Choose") == true && end == nil)
      }
      await rejected(13)
      editor.busy = true
      await rejected(8)
      precondition(editor.handlers.isEmpty && editor.key == nil)
      editor.busy = false
      // Resubscribe before the main actor runs the first stream's termination task.
      _ = open(8)
      var events = open(8)
      let firstMessage = await events.next(isolation: #isolation)
      precondition(firstMessage?.reason.contains("Control-Shift-F8") == true)
      await rejected(8)
      send(kEventHotKeyPressed, wrongKey: true)
      precondition(editor.reads == 0)
      @MainActor func press() async -> FocusedTextContext {
        send(kEventHotKeyPressed)
        send(kEventHotKeyPressed)
        send(kEventHotKeyReleased)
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
      editor.role = "AXSecureTextField"
      await refused()
      editor.role = "AXTextArea"
      editor.subrole = .success
      await refused()
      editor.subrole = .cannotComplete
      await refused()
      precondition(editor.reads == 1)
      editor.subrole = .attributeUnsupported
      let areaRead = await press()
      precondition(
        areaRead.role == "AXTextArea" && areaRead.prefix == first.prefix, "absent subrole")
      editor.subrole = .noValue
      editor.text = Array(("ab" + String(repeating: "c", count: 30) + "😀d").utf16)
      let split = await press()
      precondition(split.prefix == "b" + String(repeating: "c", count: 30), "split at caret")
      let original = editor.text[15]
      editor.text[15] = 0xD800
      await refused()
      editor.text[15] = 0xDC00
      await refused()
      editor.text[15] = original
      editor.afterRead = { editor.trusted = false }
      await refused()
      editor.trusted = true
      editor.afterRead = { editor.selection.length = 0 }
      await refused()
      editor.afterRead = { editor.focus = editor.pointer }
      await refused()
      precondition(editor.reads == 8)
      editor.focus = AXUIElementCreateApplication(getpid())
      let progress = AsyncStream<String>.makeStream()
      var steps = progress.stream.makeAsyncIterator()
      let resume = DispatchSemaphore(value: 0)
      editor.afterRead = {
        progress.continuation.yield("reading")
        resume.wait()
        precondition(Task.isCancelled)
        progress.continuation.yield("cancelled")
      }
      editor.removed = { progress.continuation.yield("removed") }
      send(kEventHotKeyPressed)
      let reading = await steps.next()
      precondition(reading == "reading")
      let consumer = Task { @MainActor in await events.next(isolation: #isolation) }
      consumer.cancel()
      let end = await consumer.value
      precondition(end == nil)
      let removed = await steps.next()
      precondition(removed == "removed" && editor.key == nil && editor.handlers.isEmpty)
      resume.signal()
      let cancelled = await steps.next()
      precondition(cancelled == "cancelled")

      var replacement = open(8)
      let ready = await replacement.next(isolation: #isolation)
      precondition(ready?.reason == firstMessage?.reason && editor.key != nil)
      module.destroy()
      var menus = module.menuCommands(context: CallContext(), args: .init(functionKey: 8))
        .makeAsyncIterator()
      let readyMenu = await menus.next(isolation: #isolation)
      precondition(readyMenu?.commands.isEmpty == true && editor.menuReads == 0)
      @MainActor func scan() async -> MenuReading {
        send(kEventHotKeyPressed)
        send(kEventHotKeyReleased)
        return await menus.next(isolation: #isolation)!
      }
      let menu = await scan()
      precondition(menu.app == "example.editor" && menu.commands.count == 1)
      precondition(menu.commands[0].path == "File → Export as PDF")
      @MainActor func invoke(_ row: MenuReading) async -> String {
        await module.invokeMenuCommand(
          context: CallContext(), args: .init(choice: row.commands[0].choice))
      }
      @MainActor func confirm(_ row: MenuReading, allow: Bool = true) async -> String {
        await approve("Export as PDF", allow) { await invoke(row) }
      }
      @MainActor func approve(
        _ action: String, _ allow: Bool, changeLayout: Bool = false,
        dismiss: ((NSWindow) -> Void)? = nil,
        _ operation: @escaping @MainActor () async -> String
      ) async -> String {
        let request = Task { @MainActor in await operation() }
        while true {
          await Task.yield()
          guard
            let panel = NSApp.windows.first(where: {
              $0.isVisible && $0.title == "Desktop Accessibility"
            }),
            let stack = panel.contentView as? NSStackView,
            let message = stack.views.first as? NSTextField,
            let buttons = stack.views.last as? NSStackView
          else { continue }
          precondition(
            message.stringValue.contains("example.editor") && message.stringValue.contains(action))
          let button = buttons.views[allow ? 1 : 0] as! NSButton
          if changeLayout { editor.letterCode += 1 }
          if let dismiss {
            dismiss(panel)
            precondition(!panel.isVisible)
          } else {
            button.performClick(nil)
          }
          break
        }
        let result = await request.value
        precondition(editor.escape == nil)
        return result
      }
      _ = NSApplication.shared
      let success = await confirm(menu)
      let replay = await invoke(menu)
      precondition(success.isEmpty && !replay.isEmpty && editor.actions == 1)
      editor.keyChar = "N"
      let chord = await scan()
      precondition(chord.commands[0].shortcut == "⇧⌘N")
      let cancelledMenu = await confirm(chord, allow: false)
      precondition(!cancelledMenu.isEmpty)
      for dismiss: (NSWindow) -> Void in [
        { $0.close() }, { $0.cancelOperation(nil) },
        { _ in send(kEventHotKeyPressed, escape: true) },
        { _ in
          send(kEventHotKeyPressed)
          send(kEventHotKeyReleased)
        },
      ] {
        let row = await scan()
        let result = await approve("Export as PDF", true, dismiss: dismiss) { await invoke(row) }
        precondition(!result.isEmpty)
      }
      _ = await menus.next(isolation: #isolation)
      let modified = await scan()
      editor.keyChar = "M"
      let mismatch = await confirm(modified)
      precondition(!mismatch.isEmpty)
      let unique = await scan()
      editor.leaves = 2
      editor.extra = true
      let collision = await confirm(unique)
      precondition(!collision.isEmpty)
      for (title, enabled) in [("", false), ("", true), ("History → Page", true)] {
        editor.extraEnabled = enabled
        editor.extraTitle = title
        let filtered = await scan()
        precondition(filtered.commands.count == 1 && filtered.omitted == 1)
      }
      editor.extra = false
      editor.emptyMenu = true
      let empty = await scan()
      precondition(empty.reason.isEmpty && empty.omitted == 1)
      editor.emptyMenu = false
      editor.leaves = 1
      let duplicate = await scan()
      editor.leaves = 2
      let ambiguous = await confirm(duplicate)
      precondition(!ambiguous.isEmpty)
      editor.leaves = 1
      let changed = await scan()
      editor.enabled = false
      let disabled = await confirm(changed)
      precondition(!disabled.isEmpty)
      let blocked = await scan()
      precondition(!blocked.commands[0].enabled)
      editor.enabled = true
      let switched = await scan()
      editor.isActive = false
      let stale = await invoke(switched)
      precondition(!stale.isEmpty && editor.actions == 1)
      editor.isActive = true
      editor.branches = 2
      editor.leaves = 509
      editor.leafReads = 0
      let overflow = await scan()
      precondition(overflow.commands.isEmpty && editor.leafReads == 0)
      editor.branches = 1
      editor.depth = 8
      editor.leaves = 497
      let full = await scan()
      precondition(full.commands.count == 497)
      editor.leaves += 1
      let wide = await scan()
      precondition(wide.commands.isEmpty && !wide.reason.isEmpty)
      editor.leaves = 1
      editor.depth = 9
      let deep = await scan()
      precondition(deep.commands.isEmpty && !deep.reason.isEmpty)
      editor.depth = 2
      editor.incomplete = true
      let partial = await scan()
      precondition(partial.commands.isEmpty && !partial.reason.isEmpty)
      module.destroy()
      editor.incomplete = false
      var targets = module.dictateHere(context: CallContext(), args: .init(functionKey: 8))
        .makeAsyncIterator()
      let initial = await targets.next(isolation: #isolation)
      precondition(initial?.recording.isEmpty == true)
      @MainActor func begin() async -> String {
        send(kEventHotKeyPressed)
        send(kEventHotKeyReleased)
        return await targets.next(isolation: #isolation)!.recording
      }
      @MainActor func insert(_ recording: String) async -> Bool {
        await module.insertDictatedText(
          context: CallContext(), args: .init(recording: recording, text: "Tea 🍵")
        ).isEmpty
      }
      let window = NSWindow(
        contentRect: NSMakeRect(0, 0, 300, 100), styleMask: [.titled], backing: .buffered,
        defer: false)
      let area = NSTextView(frame: window.contentView!.bounds)
      area.string = "Before here"
      window.contentView!.addSubview(area)
      window.makeFirstResponder(area)
      area.setSelectedRange(NSRange(location: 7, length: 4))
      editor.area = area
      let firstRecording = await begin()
      precondition(
        CFRunLoopContainsSource(
          CFRunLoopGetMain(), AXObserverGetRunLoopSource(editor.observer!), .commonModes))
      let inserted = await insert(firstRecording)
      func detached(_ observer: AXObserver) {
        precondition(
          !CFRunLoopContainsSource(
            CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .commonModes))
      }
      detached(editor.observer!)
      let repeated = await insert(firstRecording)
      precondition(inserted && !repeated && editor.writes == ["Tea 🍵"])
      precondition(area.string == "Before Tea 🍵")
      precondition(
        editor.watched == [
          "AXFocusedUIElementChanged", "AXFocusedWindowChanged", "AXApplicationDeactivated",
        ])
      let changedFocus = await begin()
      editor.focus = editor.pointer
      let moved = await insert(changedFocus)
      precondition(!moved)
      editor.focus = AXUIElementCreateApplication(getpid())
      let back = await begin()
      editor.notify!(editor.observer!, editor.pointer, "AXFocusedUIElementChanged" as CFString, nil)
      let returned = await insert(back)
      precondition(!returned)
      let hidden = await begin()
      editor.subrole = .success
      let secureWrite = await insert(hidden)
      let secureStart = await begin()
      precondition(!secureWrite && secureStart.isEmpty && editor.writes.count == 1)
      editor.subrole = .noValue
      let shortcut = await begin()
      let keys = "Command+Shift+N"
      @MainActor func dispatch(_ id: String) async -> String {
        await module.dispatchShortcut(
          context: CallContext(), args: .init(recording: id, keys: keys))
      }
      let sent = await approve(keys, true) { await dispatch(shortcut) }
      let replayShortcut = await insert(shortcut)
      precondition(sent.isEmpty && !replayShortcut && editor.events == [true, false])
      let cancelledShortcut = await begin()
      let refusal = await approve(keys, false) { await dispatch(cancelledShortcut) }
      precondition(!refusal.isEmpty && editor.events.count == 2)
      let remapped = await begin()
      let layoutChanged = await approve(keys, true, changeLayout: true) { await dispatch(remapped) }
      precondition(!layoutChanged.isEmpty && editor.events.count == 2)
      detached(editor.observer!)
      editor.shifted = false
      let plain = await begin()
      let plainResult = await approve("Command+N", true) {
        await module.dispatchShortcut(
          context: CallContext(), args: .init(recording: plain, keys: "Command+N"))
      }
      precondition(plainResult.isEmpty && editor.events == [true, false, true, false])
      let replaced = await begin()
      let prior = editor.observer!
      _ = await begin()
      detached(prior)
      let oldAttempt = await insert(replaced)
      precondition(!oldAttempt)
      editor.observable = false
      let unsupported = await begin()
      precondition(unsupported.isEmpty)
      editor.observable = true
      editor.failAfterAttach = true
      let failed = await begin()
      precondition(failed.isEmpty)
      detached(editor.observer!)
      editor.failAfterAttach = false
      editor.enabled = true
      _ = await begin()
      let retire = Task { @MainActor in await targets.next(isolation: #isolation) }
      retire.cancel()
      _ = await retire.value
      while editor.key != nil { await Task.yield() }
      detached(editor.observer!)
      targets = module.dictateHere(context: CallContext(), args: .init(functionKey: 8))
        .makeAsyncIterator()
      _ = await targets.next(isolation: #isolation)
      let stopped = await begin()
      module.destroy()
      detached(editor.observer!)
      let late = await insert(stopped)
      precondition(!late && editor.writes.count == 1)
      let closed = await replacement.next(isolation: #isolation)
      precondition(closed == nil && editor.key == nil && editor.handlers.isEmpty)
    }
  }
}
