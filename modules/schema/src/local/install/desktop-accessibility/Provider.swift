import AppKit
import Carbon
import ExactAppModules
import ExactModules
import os

final class DesktopAccessibilityModule: ExactModule {
  private var keys = [Int64: Shortcut]()

  func focusedTextContext(
    context: CallContext, args: LocalDesktopAccessibility_FocusedTextContextStreamInput
  ) -> AsyncStream<FocusedTextContext> {
    let reader = CaretReader()
    return listen(args.functionKey, empty: FocusedTextContext.empty) { key, pid, bundle, output in
      key.pending = Task { [presses = key.presses] in
        let result = await reader.read(pid, bundle, presses)
        guard !Task.isCancelled else { return }
        output.yield(key.current?() == true ? result : .empty(presses, denied))
      }
    }
  }

  func menuCommands(
    context: CallContext, args: LocalDesktopAccessibility_MenuCommandsStreamInput
  ) -> AsyncStream<MenuReading> {
    listen(
      args.functionKey,
      empty: { _, reason in
        MenuReading(app: "", reason: reason, commands: [], omitted: 0)
      }
    ) { key, pid, bundle, output in
      key.pending = Task {
        let scanner = MenuScanner(pid: pid)
        let reading = await scanner.read()
        guard !Task.isCancelled else { return }
        guard let (commands, omitted) = reading, key.current?() == true else {
          output.yield(
            MenuReading(
              app: "", reason: "Cannot read the full menu. Try again.", commands: [], omitted: 0))
          return
        }
        key.menu = (scanner, bundle, commands)
        output.yield(
          MenuReading(app: bundle, reason: "", commands: commands.map(\.command), omitted: omitted))
      }
    }
  }

  private let confirmation = Confirmation()

  func invokeMenuCommand(
    context: CallContext, args: LocalDesktopAccessibility_InvokeMenuCommandArgs
  ) async -> String {
    let refusal = "Read the menu again and choose a unique enabled command."
    for key in keys.values {
      guard let (scanner, bundle, commands) = key.menu,
        let choice = commands.first(where: { $0.command.choice == args.choice })
      else { continue }
      key.menu = nil
      let generation = key.presses
      guard choice.command.enabled, commands.filter({ $0.path == choice.path }).count == 1,
        key.current?() == true,
        await confirmation.ask(key, bundle, choice.command.path),
        key.presses == generation, let current = key.current, current(),
        await scanner.press(choice, current.valid)
      else { return refusal }
      return ""
    }
    return refusal
  }

  func dictateHere(
    context: CallContext, args: LocalDesktopAccessibility_DictateHereStreamInput
  ) -> AsyncStream<DictationTarget> {
    listen(
      args.functionKey,
      empty: { _, reason in
        DictationTarget(recording: "", app: "", reason: reason)
      }
    ) { key, pid, bundle, output in
      key.pending = Task {
        let reader = CaretReader()
        let ready = await reader.watch(pid)
        guard !Task.isCancelled else { return }
        guard ready, let current = key.current, current() else {
          output.yield(
            DictationTarget(
              recording: "", app: "", reason: "Focus an editable text field and retry."))
          return
        }
        let target = DictationTarget(recording: UUID().uuidString, app: bundle, reason: "")
        key.recording = Recording(target: target, reader: reader, pid: pid, current: current)
        output.yield(target)
      }
    }
  }

  private func take(_ id: String) -> (Shortcut, Recording)? {
    guard let key = keys.values.first(where: { $0.recording?.target.recording == id }) else {
      return nil
    }
    guard let recording = key.recording else { return nil }
    key.recording = nil
    return (key, recording)
  }

  func insertDictatedText(
    context: CallContext, args: LocalDesktopAccessibility_InsertDictatedTextArgs
  ) async -> String {
    guard let (_, request) = take(args.recording), !args.text.isEmpty, request.current(),
      await request.reader.insert(request.pid, request.current.valid, args.text)
    else { return "Focus the original field and start a new recording." }
    return ""
  }

  func dispatchShortcut(
    context: CallContext, args: LocalDesktopAccessibility_DispatchShortcutArgs
  ) async -> String {
    guard let (key, request) = take(args.recording), request.current(),
      let chord = Chord(args.keys),
      await confirmation.ask(key, request.target.app, args.keys),
      Chord(args.keys) == chord,
      await request.reader.verify(request.pid), request.current(),
      chord.send(request.pid)
    else { return "Start again in the editor and confirm Command or Command+Shift with a letter." }
    return ""
  }

  private func listen<Value: Sendable>(
    _ number: Int64, empty: @escaping (Int64, String) -> Value,
    read: @escaping @MainActor (Shortcut, pid_t, String, AsyncStream<Value>.Continuation) -> Void
  ) -> AsyncStream<Value> {
    AsyncStream(bufferingPolicy: .bufferingNewest(1)) { output in
      // A replacement stream can open before the termination task runs on the main actor.
      if let old = keys[number], old.retired.withLock({ $0 }) {
        old.stop()
        keys[number] = nil
      }
      let key = Shortcut(confirmation)
      key.finish = { output.finish() }
      key.press = { [weak key] in
        guard let key else { return }
        key.pending?.cancel()
        key.invalidate()
        key.presses += 1
        guard permitted, let app = NSWorkspace.shared.frontmostApplication,
          let bundle = app.bundleIdentifier
        else {
          output.yield(empty(key.presses, denied))
          return
        }
        let active = OSAllocatedUnfairLock(initialState: true)
        key.active = active
        key.current = Destination(
          foreground: { app.isActive },
          valid: { [retired = key.retired] in
            permitted && active.withLock { $0 } && !retired.withLock { $0 }
          })
        read(key, app.processIdentifier, bundle, output)
      }
      guard keys[number] == nil, key.register(number) else {
        output.yield(empty(0, "Choose another function key from F1 to F12."))
        key.stop()
        return
      }
      keys[number] = key
      output.onTermination = { [weak self, weak key, retired = key.retired] _ in
        retired.withLock { $0 = true }
        Task { @MainActor in
          guard let key, self?.keys[number] === key else { return }
          key.stop()
          self?.keys[number] = nil
        }
      }
      output.yield(empty(0, "Press Control-Shift-F\(number) in the target app."))
    }
  }

  override func destroy() {
    confirmation.cancel()
    for key in keys.values { key.stop() }
    keys.removeAll()
  }
}

extension FocusedTextContext {
  fileprivate static func empty(_ presses: Int64, _ reason: String) -> Self {
    Self(
      presses: presses, reason: reason, app: "", control: "", role: "", editable: false,
      selectionLength: 0, prefix: "")
  }
}

@MainActor
private final class Shortcut {
  let confirmation: Confirmation

  init(_ confirmation: Confirmation) { self.confirmation = confirmation }

  let hotKey = EventHotKeyID(
    signature: .random(in: 1...UInt32.max), id: .random(in: 1...UInt32.max))
  var finish: (() -> Void)?
  var press: (() -> Void)?
  var current: Destination?
  var recording: Recording?
  var active: OSAllocatedUnfairLock<Bool>?
  var menu: (MenuScanner, String, [Choice])?
  let retired = OSAllocatedUnfairLock(initialState: false)
  var handler: EventHandlerRef?
  var key: EventHotKeyRef?
  var down = false
  var presses: Int64 = 0
  var pending: Task<Void, Never>?

  func register(_ number: Int64) -> Bool {
    let codes = [
      kVK_F1, kVK_F2, kVK_F3, kVK_F4, kVK_F5, kVK_F6,
      kVK_F7, kVK_F8, kVK_F9, kVK_F10, kVK_F11, kVK_F12,
    ]
    guard (1...12).contains(number) else { return false }
    var events = [kEventHotKeyPressed, kEventHotKeyReleased].map {
      EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32($0))
    }
    let target = GetApplicationEventTarget()
    let callback: EventHandlerUPP = { _, event, data in
      var hot = EventHotKeyID()
      guard let data, let event,
        GetEventParameter(
          event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID),
          nil, MemoryLayout.size(ofValue: hot), nil, &hot) == noErr
      else { return OSStatus(eventNotHandledErr) }
      let key = Unmanaged<Shortcut>.fromOpaque(data).takeUnretainedValue()
      return MainActor.assumeIsolated {
        guard hot.signature == key.hotKey.signature else { return OSStatus(eventNotHandledErr) }
        if hot.id == ~key.hotKey.id, key.confirmation.owner === key {
          if GetEventKind(event) == kEventHotKeyPressed { key.confirmation.cancel() }
          return noErr
        }
        guard hot.id == key.hotKey.id else {
          return OSStatus(eventNotHandledErr)
        }
        key.edge(GetEventKind(event) == kEventHotKeyPressed)
        return noErr
      }
    }
    guard
      InstallEventHandler(
        target, callback, 2, &events, Unmanaged.passUnretained(self).toOpaque(), &handler
      ) == noErr
    else { return false }
    return RegisterEventHotKey(
      UInt32(codes[Int(number) - 1]), UInt32(controlKey | shiftKey),
      hotKey, target, 0, &key) == noErr
  }

  func invalidate() {
    if confirmation.owner === self { confirmation.cancel() }
    active?.withLock { $0 = false }
    current = nil
    menu = nil
    recording = nil
  }

  func stop() {
    pending?.cancel()
    if let key { UnregisterEventHotKey(key) }
    if let handler { RemoveEventHandler(handler) }
    key = nil
    handler = nil
    retired.withLock { $0 = true }
    invalidate()
    finish?()
  }

  func edge(_ pressed: Bool) {
    guard pressed != down, !retired.withLock({ $0 }) else { return }
    down = pressed
    if pressed { press?() }
  }
}

private let denied = "Check Accessibility permission and focus the target app."

private var permitted: Bool {
  !Task.isCancelled && AXIsProcessTrusted() && !IsSecureEventInputEnabled()
}

private struct Recording {
  let target: DictationTarget
  let reader: CaretReader
  let pid: pid_t
  let current: Destination
}

private struct Destination {
  let foreground: @MainActor () -> Bool
  let valid: @Sendable () -> Bool

  @MainActor func callAsFunction() -> Bool { valid() && foreground() }
}

// AX messages can wait on the editor. Keep them off the main thread.
private actor CaretReader {
  private var previous: AXUIElement?
  private var control = ""

  func read(_ pid: pid_t, _ bundle: String, _ presses: Int64) -> FocusedTextContext {
    let failure = FocusedTextContext.empty(presses, "Focus a regular text field and try again.")
    guard let start = focus(pid) else { return failure }
    let end = start.selection.location
    let length = min(32, end)
    var range = CFRange(location: end - length, length: length)
    var prefix = ""
    if length > 0 {
      var value: CFTypeRef?
      guard let parameter = AXValueCreate(.cfRange, &range), permitted,
        AXUIElementCopyParameterizedAttributeValue(
          start.field, kAXStringForRangeParameterizedAttribute as CFString, parameter, &value
        ) == .success, let value, CFGetTypeID(value) == CFStringGetTypeID()
      else { return failure }
      let text = value as! CFString
      guard CFStringGetLength(text) == length else { return failure }
      var units = [UniChar](repeating: 0, count: length)
      CFStringGetCharacters(text, CFRange(location: 0, length: length), &units)
      let skip = range.location > 0 && CFStringIsSurrogateLowCharacter(units[0]) ? 1 : 0
      let trim = CFStringIsSurrogateHighCharacter(units[length - 1]) ? 1 : 0
      let window = units.dropFirst(skip).dropLast(trim)
      prefix = String(decoding: window, as: UTF16.self)
      guard prefix.utf16.elementsEqual(window) else { return failure }
    }
    guard let current = focus(pid), CFEqual(start.field, current.field),
      current.role == start.role, current.editable == start.editable,
      current.selection.location == start.selection.location,
      current.selection.length == start.selection.length, permitted
    else { return failure }
    if previous.map({ CFEqual($0, start.field) }) != true {
      previous = start.field
      control = UUID().uuidString
    }
    return FocusedTextContext(
      presses: presses, reason: "", app: bundle, control: control, role: start.role,
      editable: start.editable, selectionLength: Int64(start.selection.length), prefix: prefix)
  }

  private final class Observation {
    let observer: AXObserver

    init(_ observer: AXObserver) {
      self.observer = observer
      CFRunLoopAddSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .commonModes)
    }

    deinit {
      CFRunLoopSourceInvalidate(AXObserverGetRunLoopSource(observer))
    }
  }

  private var observation: Observation?
  private var original: AXUIElement?

  func watch(_ pid: pid_t) -> Bool {
    var watch: AXObserver?
    guard let start = focus(pid), start.editable,
      AXObserverCreate(
        pid,
        { observer, _, _, _ in
          // Losing focus invalidates the recording even if focus comes back.
          CFRunLoopSourceInvalidate(AXObserverGetRunLoopSource(observer))
        }, &watch) == .success, let watch
    else { return false }
    let app = AXUIElementCreateApplication(pid)
    for name in [
      kAXFocusedUIElementChangedNotification, kAXFocusedWindowChangedNotification,
      kAXApplicationDeactivatedNotification,
    ] {
      guard AXObserverAddNotification(watch, app, name as CFString, nil) == .success
      else { return false }
    }
    observation = Observation(watch)
    original = start.field
    return verify(pid)
  }

  func verify(_ pid: pid_t) -> Bool {
    guard let observer = observation?.observer, let original, let now = focus(pid), now.editable,
      CFEqual(original, now.field)
    else { return false }
    return CFRunLoopSourceIsValid(AXObserverGetRunLoopSource(observer))
  }

  func insert(_ pid: pid_t, _ current: @Sendable () -> Bool, _ text: String) -> Bool {
    guard current(), verify(pid), let original, current() else { return false }
    return AXUIElementSetAttributeValue(
      original, kAXSelectedTextAttribute as CFString, text as CFString) == .success
  }

  private func focus(_ pid: pid_t) -> (
    field: AXUIElement, role: String, editable: Bool, selection: CFRange
  )? {
    guard permitted else { return nil }
    let app = AXUIElementCreateApplication(pid)
    func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
      var value: CFTypeRef?
      guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else {
        return nil
      }
      return value
    }
    guard attribute(app, kAXFrontmostAttribute) as? Bool == true,
      let raw = attribute(app, kAXFocusedUIElementAttribute),
      CFGetTypeID(raw) == AXUIElementGetTypeID()
    else { return nil }
    let field = raw as! AXUIElement
    var owner: pid_t = 0
    var subrole: CFTypeRef?
    var settable = DarwinBoolean(false)
    var selection = CFRange()
    guard AXUIElementGetPid(field, &owner) == .success, owner == pid,
      attribute(field, kAXFocusedAttribute) as? Bool == true,
      let enabled = attribute(field, kAXEnabledAttribute) as? Bool,
      let role = attribute(field, kAXRoleAttribute) as? String,
      role == kAXTextAreaRole || role == kAXTextFieldRole
    else { return nil }
    switch AXUIElementCopyAttributeValue(field, kAXSubroleAttribute as CFString, &subrole) {
    case .noValue, .attributeUnsupported: break
    case .success where subrole as? String == kAXSearchFieldSubrole: break
    default: return nil
    }
    guard
      AXUIElementIsAttributeSettable(field, kAXSelectedTextAttribute as CFString, &settable)
        == .success,
      let value = attribute(field, kAXSelectedTextRangeAttribute),
      CFGetTypeID(value) == AXValueGetTypeID(),
      AXValueGetValue(value as! AXValue, .cfRange, &selection),
      let count = attribute(field, kAXNumberOfCharactersAttribute) as? Int,
      selection.location >= 0, selection.location <= count,
      selection.length >= 0, selection.length <= count - selection.location
    else { return nil }
    return (field, role, enabled && settable.boolValue, selection)
  }
}

private struct Choice: Sendable {
  let command: MenuCommand
  let path: [String]
}

private struct MenuScanner {
  let pid: pid_t
  private enum ScanError: Error { case incomplete }

  func read() async -> ([Choice], Int64)? {
    guard let (rows, omitted) = try? scan() else { return nil }
    return (rows.map { Choice(command: $0.command, path: $0.path) }, omitted)
  }

  func press(_ choice: Choice, _ current: @Sendable () -> Bool) async -> Bool {
    guard current(), let matches = try? scan().rows.filter({ $0.path == choice.path }),
      matches.count == 1, let row = matches.first, row.command.enabled,
      row.command.shortcut == choice.command.shortcut, current(),
      stillEnabled(row.item), current()
    else { return false }
    return AXUIElementPerformAction(row.item, kAXPressAction as CFString) == .success
  }

  private func stillEnabled(_ item: AXUIElement) -> Bool {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(item, kAXEnabledAttribute as CFString, &value) == .success
      && value as? Bool == true
  }

  private func scan() throws -> (
    rows: [(command: MenuCommand, path: [String], item: AXUIElement)], omitted: Int64
  ) {
    let app = AXUIElementCreateApplication(pid)
    // Reserve the bar and then each full sibling list before descending.
    var remaining = 511
    var omitted: Int64 = 0
    var rows: [(MenuCommand, [String], AXUIElement)] = []

    func value(_ node: AXUIElement, _ name: String, optional: Bool = false) throws -> CFTypeRef? {
      var result: CFTypeRef?
      guard permitted else { throw ScanError.incomplete }
      switch AXUIElementCopyAttributeValue(node, name as CFString, &result) {
      case .success where result != nil: return result
      case .noValue, .attributeUnsupported:
        if optional { return nil }
        fallthrough
      default: throw ScanError.incomplete
      }
    }

    func shortcut(_ node: AXUIElement) throws -> String {
      let character = try value(node, kAXMenuItemCmdCharAttribute, optional: true)
      let key: String
      if let character {
        guard let text = character as? String else { throw ScanError.incomplete }
        key = text
      } else if let glyph = try value(node, kAXMenuItemCmdGlyphAttribute, optional: true) {
        guard let code = glyph as? Int else { throw ScanError.incomplete }
        key = "Glyph \(code)"
      } else if let virtual = try value(node, kAXMenuItemCmdVirtualKeyAttribute, optional: true) {
        guard let code = virtual as? Int else { throw ScanError.incomplete }
        key = "Key \(code)"
      } else {
        return ""
      }
      guard let flags = try value(node, kAXMenuItemCmdModifiersAttribute) as? Int,
        (0...15).contains(flags)
      else { throw ScanError.incomplete }
      return (flags & 4 != 0 ? "⌃" : "") + (flags & 2 != 0 ? "⌥" : "")
        + (flags & 1 != 0 ? "⇧" : "") + (flags & 8 == 0 ? "⌘" : "") + key
    }

    func visit(_ node: AXUIElement, _ expected: String, _ path: [String], _ active: Bool) throws {
      var owner: pid_t = 0
      var count = 0
      let children = kAXChildrenAttribute as CFString
      guard AXUIElementGetPid(node, &owner) == .success, owner == pid,
        try value(node, kAXRoleAttribute) as? String == expected,
        let enabled = try value(node, kAXEnabledAttribute) as? Bool,
        AXUIElementGetAttributeValueCount(node, children, &count) == .success,
        count >= 0, count <= remaining
      else { throw ScanError.incomplete }
      remaining -= count
      var next = path
      let available = active && enabled
      let childRole: String
      switch expected {
      case kAXMenuBarRole: childRole = kAXMenuBarItemRole
      case kAXMenuRole:
        if count == 0 { omitted += 1 }
        childRole = kAXMenuItemRole
      default:
        guard path.count < 8, count <= 1,
          let title = try value(node, kAXTitleAttribute) as? String
        else { throw ScanError.incomplete }
        if title.isEmpty || title.contains(" → ") || (expected == kAXMenuBarItemRole && count == 0)
        {
          omitted += 1
          return
        }
        guard title.rangeOfCharacter(from: .newlines) == nil else { throw ScanError.incomplete }
        next.append(title)
        if count == 0 {
          let command = MenuCommand(
            choice: UUID().uuidString, path: next.joined(separator: " → "),
            enabled: available, shortcut: try shortcut(node))
          rows.append((command, next, node))
          return
        }
        childRole = kAXMenuRole
      }
      if count > 0 {
        var raw: CFArray?
        guard AXUIElementCopyAttributeValues(node, children, 0, count, &raw) == .success,
          let raw, CFArrayGetCount(raw) == count
        else { throw ScanError.incomplete }
        for child in raw as [AnyObject] {
          guard CFGetTypeID(child) == AXUIElementGetTypeID() else { throw ScanError.incomplete }
          try visit(child as! AXUIElement, childRole, next, available)
        }
        var finalCount = 0
        guard AXUIElementGetAttributeValueCount(node, children, &finalCount) == .success,
          finalCount == count
        else { throw ScanError.incomplete }
      }
    }

    guard try value(app, kAXFrontmostAttribute) as? Bool == true,
      let bar = try value(app, kAXMenuBarAttribute), CFGetTypeID(bar) == AXUIElementGetTypeID()
    else { throw ScanError.incomplete }
    try visit(bar as! AXUIElement, kAXMenuBarRole, [], true)
    guard try value(app, kAXFrontmostAttribute) as? Bool == true else { throw ScanError.incomplete }
    return (rows, omitted)
  }
}

// A regular alert would take focus from the destination.
@MainActor
private final class ConfirmationPanel: NSPanel {
  override func cancelOperation(_ sender: Any?) { close() }
}

@MainActor
private final class Confirmation: NSObject, NSWindowDelegate {
  weak var owner: Shortcut?
  private var escape: EventHotKeyRef?
  private var panel: NSPanel?
  private var reply: CheckedContinuation<Bool, Never>?

  func ask(_ key: Shortcut, _ app: String, _ action: String) async -> Bool {
    guard panel == nil, !Task.isCancelled,
      let screen = NSScreen.main ?? NSScreen.screens.first(where: {
        $0.frame.contains(NSEvent.mouseLocation)
      }) ?? NSScreen.screens.first
    else { return false }
    let label = NSTextField(wrappingLabelWithString: "Allow in \(app)?\n\(action)")
    label.preferredMaxLayoutWidth = 400
    let cancelButton = NSButton(title: "Cancel", target: self, action: #selector(cancel))
    cancelButton.keyEquivalent = "\u{1b}"
    let buttons = NSStackView(views: [
      cancelButton,
      NSButton(title: "Allow Once", target: self, action: #selector(allow)),
    ])
    let stack = NSStackView(views: [label, buttons])
    stack.orientation = .vertical
    stack.spacing = 16
    stack.edgeInsets = NSEdgeInsets(top: 20, left: 20, bottom: 20, right: 20)
    let size = stack.fittingSize
    guard size.width < screen.visibleFrame.width, size.height < screen.visibleFrame.height
    else { return false }
    let window = ConfirmationPanel(
      contentRect: NSRect(origin: .zero, size: size),
      styleMask: [.titled, .nonactivatingPanel], backing: .buffered, defer: false)
    window.title = "Desktop Accessibility"
    window.contentView = stack
    window.level = .floating
    window.hidesOnDeactivate = false
    window.setFrameOrigin(
      NSPoint(
        x: screen.visibleFrame.midX - window.frame.width / 2,
        y: screen.visibleFrame.midY - window.frame.height / 2))
    // The editor still receives keyboard events while the panel is visible.
    let cancelKey = EventHotKeyID(signature: key.hotKey.signature, id: ~key.hotKey.id)
    guard
      RegisterEventHotKey(UInt32(kVK_Escape), 0, cancelKey, GetApplicationEventTarget(), 0, &escape)
        == noErr
    else { return false }
    owner = key
    window.delegate = self
    panel = window
    return await withTaskCancellationHandler {
      await withCheckedContinuation { continuation in
        reply = continuation
        window.orderFrontRegardless()
      }
    } onCancel: {
      Task { @MainActor in
        if self.panel === window { self.cancel() }
      }
    }
  }

  func windowWillClose(_ notification: Notification) {
    if notification.object as? NSWindow === panel { finish(false) }
  }

  @objc func cancel() { finish(false) }
  @objc private func allow() { finish(true) }

  private func finish(_ allowed: Bool) {
    if let escape { UnregisterEventHotKey(escape) }
    escape = nil
    owner = nil
    panel?.delegate = nil
    panel?.orderOut(nil)
    panel = nil
    reply?.resume(returning: allowed)
    reply = nil
  }
}

private struct Chord: Equatable {
  let code: CGKeyCode
  let flags: CGEventFlags

  @MainActor init?(_ keys: String) {
    guard let letter = keys.last, letter.isASCII, letter.isUppercase,
      keys == "Command+\(letter)" || keys == "Command+Shift+\(letter)",
      let source = TISCopyCurrentKeyboardLayoutInputSource()?.takeRetainedValue(),
      let property = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData)
    else { return nil }
    let data = Unmanaged<CFData>.fromOpaque(property).takeUnretainedValue()
    guard let bytes = CFDataGetBytePtr(data) else { return nil }
    let layout = UnsafeRawPointer(bytes).assumingMemoryBound(to: UCKeyboardLayout.self)
    let shifted = keys.contains("Shift")
    let modifiers = cmdKey | (shifted ? shiftKey : 0)
    let keyboard = UInt32(LMGetKbdType())
    defer { withExtendedLifetime(source) {} }
    let matches = (0..<128).compactMap { key -> CGKeyCode? in
      var state: UInt32 = 0
      var length = 0
      var char: UniChar = 0
      guard
        UCKeyTranslate(
          layout, UInt16(key), UInt16(kUCKeyActionDown), UInt32(modifiers >> 8),
          keyboard, OptionBits(kUCKeyTranslateNoDeadKeysMask), &state, 1, &length, &char) == noErr,
        length == 1, char < 128,
        String(decoding: [char], as: UTF16.self).uppercased() == String(letter)
      else { return nil }
      return UInt16(key)
    }
    guard matches.count == 1 else { return nil }
    code = matches[0]
    flags = shifted ? [.maskCommand, .maskShift] : .maskCommand
  }

  func send(_ pid: pid_t) -> Bool {
    guard let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true),
      let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false)
    else { return false }
    down.flags = flags
    up.flags = flags
    down.postToPid(pid)
    up.postToPid(pid)
    return true
  }
}
