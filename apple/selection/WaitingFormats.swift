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
  private var scheduled = false

  init(_ host: SessionView) {
    // An input method can finish without an edit or a change of the selection.
    observer = CFRunLoopObserverCreateWithHandler(
      nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 1
    ) { [weak self, weak host, session = host.session] _, _ in
      guard let self, let host else { return }
      // A closed window can keep its marked text.
      guard host.session == session else {
        host.waitingFormats = nil
        return
      }
      guard !scheduled, !host.composesText else { return }
      // The field can still have queued work with the finished text.
      scheduled = true
      DispatchQueue.main.async { [weak self, weak host] in
        guard let self, let host else { return }
        scheduled = false
        guard !host.composesText else { return }
        host.waitingFormats = nil
        for command in commands { _ = command(host) }
      }
    }
    CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
  }

  deinit { observer.map(CFRunLoopObserverInvalidate) }
}

@MainActor extension SessionView {
  fileprivate var waitingFormats: WaitingFormats? {
    get { objc_getAssociatedObject(self, WaitingFormats.key) as? WaitingFormats }
    set {
      objc_setAssociatedObject(
        self, WaitingFormats.key, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  /// A missing owner means the batch had no settled field for this command.
  func formatMarkdown(_ edit: TextReplacement, owner: UInt32?) -> Bool {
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
}
