import Foundation

/// The words for a pill: its Markdown source, its label or its name.
enum PillWords { case source, label, spoken }

/// Whether a text shows characters that are not its own: a pill, or a sign that holds room.
func hasStandIns(_ text: NSAttributedString, _ range: NSRange) -> Bool {
  if text.containsAttachments(in: range) { return true }
  var found = false
  text.enumerateAttribute(runRoomKey, in: range) { sign, _, stop in
    if sign != nil { (found, stop.pointee) = (true, true) }
  }
  return found
}

/// The text of a range as its app wrote it, with words in the place of each pill and without the
/// signs that hold room.
func atomSource(
  _ text: NSAttributedString, _ range: NSRange, _ words: PillWords = .source
) -> String {
  let result = NSMutableString(string: (text.string as NSString).substring(with: range))
  // Two equal pills side by side share one run of attributes, so each character is read alone.
  for at in (0..<range.length).reversed() {
    let attributes = text.attributes(at: range.location + at, effectiveRange: nil)
    let own = attributes[runRoomKey] == nil ? pillWords(attributes[.attachment], words) : ""
    if let own { result.replaceCharacters(in: NSRange(location: at, length: 1), with: own) }
  }
  return result as String
}

/// The range in the text that the app wrote.
func appRange(_ text: NSAttributedString, _ range: NSRange) -> NSRange {
  let before = atomSource(text, NSRange(location: 0, length: range.location), .label)
  return NSRange(
    location: before.utf16.count, length: atomSource(text, range, .label).utf16.count)
}

/// Plain destinations see the label. A field with atoms can restore the token.
struct AtomTransfer {
  static let type = "dev.exact.atom-source"
  let plain, source: String

  init(_ plain: String, _ source: String) {
    self.plain = plain
    self.source = source
  }

  init(_ text: NSAttributedString, _ ranges: [NSRange]) {
    self.init(
      ranges.map { atomSource(text, $0, .label) }.joined(),
      ranges.map { atomSource(text, $0) }.joined())
  }
}

#if canImport(UIKit)
  import UIKit
  typealias AtomBoard = UIPasteboard

  extension AtomTransfer {
    @MainActor func write(to board: AtomBoard) -> Bool {
      board.items = [["public.utf8-plain-text": plain, Self.type: Data(source.utf8)]]
      return true
    }

    @MainActor func dragItem() -> UIDragItem {
      let provider = NSItemProvider(object: plain as NSString)
      provider.registerDataRepresentation(forTypeIdentifier: Self.type, visibility: .all) { done in
        done(Data(source.utf8), nil)
        return nil
      }
      return UIDragItem(itemProvider: provider)
    }
  }
#else
  import AppKit
  typealias AtomBoard = NSPasteboard

  extension AtomTransfer {
    static let sourceType = NSPasteboard.PasteboardType(type)
    @MainActor func write(to board: AtomBoard) -> Bool {
      board.clearContents()
      return board.setString(plain, forType: .string)
        && board.setString(source, forType: Self.sourceType)
    }
  }
#endif

/// The selected text of a group, whose range is in its document. Each paragraph comes with its
/// place there.
@MainActor func copyParagraphs(
  _ text: String, _ range: NSRange, to board: AtomBoard,
  _ paragraphs: () -> [(NSAttributedString, Int)]
) -> Bool {
  let source = NSMutableString(string: text)
  let plain = NSMutableString(string: text)
  for (text, start) in paragraphs().reversed() {
    let cut = NSIntersectionRange(range, NSRange(location: start, length: text.length))
    guard cut.length > 0 else { continue }
    let local = NSRange(location: cut.location - start, length: cut.length)
    let place = NSRange(location: cut.location - range.location, length: cut.length)
    source.replaceCharacters(in: place, with: atomSource(text, local))
    plain.replaceCharacters(in: place, with: atomSource(text, local, .label))
  }
  return AtomTransfer(plain as String, source as String).write(to: board)
}

let runRoomKey = NSAttributedString.Key("ExactRunRoom")

// A text with inline atoms links the concrete overload.
@inline(__always) private func pillWords<T>(_: T, _: PillWords) -> String? { nil }
