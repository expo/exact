import Foundation

// Linked only for a plan that has a Markdown editor and sends `format`.
// FormatMarkdown.swift of each host has `format(_:)` and `composesText`.

/// Why a `format` changes nothing, as the log says it.
enum FormatRefusal: String {
  case noField = "No Markdown field with this id is open for editing."
  case noChange = "It does not apply to this text or selection."
  case noFocus = "The field did not take the focus."
}

extension TextReplacement {
  /// The parts of a `format`, which the wire carries as one text.
  var words: (command: String, argument: String) {
    let parts = text.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: false)
    return (String(parts[0]), parts.count == 2 ? String(parts[1]) : "")
  }
}

/// Holds each `format` that arrives while an input method composes.
@MainActor private final class WaitingFormats {
  static let key = unsafeBitCast(WaitingFormats.self, to: UnsafeRawPointer.self)
  var commands: [(SessionView) -> Bool] = []
  private var observer: CFRunLoopObserver?

  init(_ host: SessionView) {
    // An input method can finish without an edit or a change of the selection.
    observer = CFRunLoopObserverCreateWithHandler(
      nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 1
    ) { [weak host] _, _ in
      guard let host, !host.composesText else { return }
      // The field can still have queued work with the finished text.
      DispatchQueue.main.async { [weak host] in host?.runWaitingFormats() }
    }
    CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
  }

  deinit { observer.map(CFRunLoopObserverInvalidate) }
}

extension SessionView {
  private var waitingFormats: WaitingFormats? {
    get { objc_getAssociatedObject(self, WaitingFormats.key) as? WaitingFormats }
    set {
      objc_setAssociatedObject(
        self, WaitingFormats.key, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  /// Runs a `format`, or holds it until the composition has ended. `owner` is the generation of
  /// the field if the caller knows it. True if the command changed the field.
  func formatMarkdown(_ edit: TextReplacement, owner: UInt32?) -> Bool {
    let owner = owner ?? snapshot?.node(edit.node)?.generation
    let command = { [session] (host: SessionView) -> Bool in
      // The field, or the whole session, can have been replaced in the meantime.
      let lives =
        owner != nil && host.session == session
        && host.snapshot?.node(edit.node)?.generation == owner
      guard let refusal = lives ? host.format(edit) : .noField else { return true }
      NSLog(
        "%@",
        "`format` with \(edit.words.command.debugDescription) changes nothing. "
          + refusal.rawValue)
      return false
    }
    // A later command must not overtake one that waits.
    guard owner != nil, waitingFormats != nil || composesText else { return command(self) }
    let waiting = waitingFormats ?? WaitingFormats(self)
    waiting.commands.append(command)
    waitingFormats = waiting
    return false
  }

  fileprivate func runWaitingFormats() {
    guard let waiting = waitingFormats, !composesText else { return }
    waitingFormats = nil
    for command in waiting.commands { _ = command(self) }
  }
}
