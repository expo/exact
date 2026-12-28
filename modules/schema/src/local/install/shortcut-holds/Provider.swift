import AppKit
import Carbon
import ExactAppModules
import ExactModules
import os

final class ShortcutHoldsModule: ExactModule {
  private var current: Holds?

  func shortcutHolds(
    context: CallContext, args: LocalShortcutHolds_ShortcutHoldsStreamInput
  ) -> AsyncThrowingStream<ShortcutHold, Error> {
    AsyncThrowingStream(bufferingPolicy: .bufferingOldest(16)) { output in
      if let current, current.retired.withLock({ $0 }) { destroy() }
      guard current == nil else {
        output.yield(ShortcutHold(phase: "unavailable", keys: "", reason: "busy"))
        output.finish()
        return
      }
      let holds = Holds(output, args.cancelOnEscape == true)
      current = holds
      output.onTermination = { [weak self, weak holds, retired = holds.retired] _ in
        retired.withLock { $0 = true }
        Task { @MainActor in
          if let holds, self?.current === holds { self?.destroy() }
        }
      }
      holds.start(args.keys)
    }
  }

  override func destroy() {
    current?.stop()
    current = nil
  }
}

@MainActor private final class Holds {
  private static let extraModifiers: CGEventFlags = [.maskShift, .maskCommand, .maskAlternate]
  let retired = OSAllocatedUnfairLock(initialState: false)
  let output: AsyncThrowingStream<ShortcutHold, Error>.Continuation
  let exclusive: Bool
  var modifiers, escape: CFMachPort?
  var observers = [NSObjectProtocol]()
  var watchdog: Timer?
  enum Position: String {
    case up
    case fn = "Fn"
    case chord = "Control+Fn"
    case waitForUp
  }
  var bindings = Set<Position>()
  var position = Position.up
  var active: String { bindings.contains(position) ? position.rawValue : "" }

  init(_ output: AsyncThrowingStream<ShortcutHold, Error>.Continuation, _ exclusive: Bool) {
    self.output = output
    self.exclusive = exclusive
  }

  func start(_ keys: [String]) {
    for key in keys {
      switch key {
      case "Fn", "Globe": bindings.insert(.fn)
      case "Control+Fn", "Fn+Control": bindings.insert(.chord)
      default: return fail("unsupported")
      }
    }
    guard !bindings.isEmpty else { return fail("unsupported") }
    guard authorized() else { return }
    modifiers = tap(.flagsChanged, .listenOnly)
    guard modifiers != nil else { return fail("unsupported") }
    let center = NotificationCenter.default
    observers = [
      center.addObserver(
        forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main
      ) { [weak self] _ in
        MainActor.assumeIsolated { _ = self?.authorized() }
      },
      center.addObserver(
        forName: NSApplication.willTerminateNotification, object: nil, queue: .main
      ) { [weak self] _ in
        MainActor.assumeIsolated { self?.stop() }
      },
    ]
    send("ready")
  }

  private func authorized() -> Bool {
    if !CGPreflightListenEventAccess() {
      fail("input-monitoring")
    } else if exclusive && !AXIsProcessTrusted() {
      fail("accessibility")
    } else if IsSecureEventInputEnabled() {
      fail("secure-input")
    } else if let modifiers, !CGEvent.tapIsEnabled(tap: modifiers) {
      fail("unsupported")
    } else if let escape, !CGEvent.tapIsEnabled(tap: escape) {
      fail("unsupported")
    } else {
      return true
    }
    return false
  }

  private func tap(_ type: CGEventType, _ options: CGEventTapOptions) -> CFMachPort? {
    guard
      let port = CGEvent.tapCreate(
        tap: .cgSessionEventTap, place: .headInsertEventTap, options: options,
        eventsOfInterest: 1 << type.rawValue,
        callback: { _, kind, event, data in
          let code = Int(event.getIntegerValueField(.keyboardEventKeycode))
          if kind == .keyDown
            && (code != kVK_Escape || event.getIntegerValueField(.keyboardEventAutorepeat) != 0)
          {
            return Unmanaged.passUnretained(event)
          }
          let holds = Unmanaged<Holds>.fromOpaque(data!).takeUnretainedValue()
          let flags = event.flags
          let consumed = MainActor.assumeIsolated { holds.handle(kind, code, flags) }
          return consumed ? nil : Unmanaged.passUnretained(event)
        }, userInfo: Unmanaged.passUnretained(self).toOpaque()
      )
    else { return nil }
    guard let source = CFMachPortCreateRunLoopSource(nil, port, 0) else {
      CFMachPortInvalidate(port)
      return nil
    }
    CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes)
    return port
  }

  private func handle(_ kind: CGEventType, _ code: Int, _ flags: CGEventFlags) -> Bool {
    guard !retired.withLock({ $0 }), authorized() else { return false }
    switch kind {
    case .flagsChanged:
      change(code, flags)
    case .keyDown:
      guard escape != nil, flags.contains(.maskSecondaryFn),
        flags.intersection(Self.extraModifiers).isEmpty,
        flags.contains(.maskControl) == (position == .chord)
      else { return false }
      let keys = active
      position = .waitForUp
      disarm()
      // This hold owns Escape even if reporting the cancellation overflows the stream.
      send("cancelled", keys)
      return true
    default:
      fail("unsupported")
    }
    return false
  }

  private func change(_ code: Int, _ flags: CGEventFlags) {
    // Navigation keys can carry the Fn flag. Only a physical Fn edge starts a hold.
    let control = code == kVK_Control || code == kVK_RightControl
    guard code == kVK_Function || (control && position != .up) else { return }
    let previous = active
    if !flags.contains(.maskSecondaryFn) {
      position = .up
    } else if position == .waitForUp || !flags.intersection(Self.extraModifiers).isEmpty {
      position = .waitForUp
    } else if flags.contains(.maskControl) {
      position = .chord
    } else {
      position = position == .chord ? .waitForUp : .fn
    }
    guard previous != active else { return }
    if active.isEmpty { disarm() }
    if !previous.isEmpty && !send("released", previous) { return }
    guard !active.isEmpty else { return }
    if exclusive && escape == nil {
      escape = tap(.keyDown, .defaultTap)
      guard escape != nil else {
        position = .waitForUp
        return fail("unsupported")
      }
    }
    // Secure input or a revoked grant can hide the release without disabling the tap.
    if watchdog == nil {
      let timer = Timer(timeInterval: 0.25, repeats: true) { [weak self] _ in
        MainActor.assumeIsolated { _ = self?.authorized() }
      }
      RunLoop.main.add(timer, forMode: .common)
      watchdog = timer
    }
    send("pressed", active)
  }

  private func disarm() {
    watchdog?.invalidate()
    watchdog = nil
    if let escape { CFMachPortInvalidate(escape) }
    escape = nil
  }

  private func fail(_ reason: String) {
    disarm()
    send(active.isEmpty ? "unavailable" : "cancelled", active, reason)
    stop()
  }

  @discardableResult
  private func send(_ phase: String, _ keys: String = "", _ reason: String = "") -> Bool {
    switch output.yield(ShortcutHold(phase: phase, keys: keys, reason: reason)) {
    case .enqueued: return true
    case .dropped:
      output.finish(
        throwing: ModuleCallError.declaredRefusal(reason: "Shortcut hold stream overflow."))
    default: break
    }
    stop()
    return false
  }

  func stop() {
    disarm()
    if let modifiers { CFMachPortInvalidate(modifiers) }
    modifiers = nil
    observers.forEach(NotificationCenter.default.removeObserver)
    observers.removeAll()
    output.finish()
  }
}
