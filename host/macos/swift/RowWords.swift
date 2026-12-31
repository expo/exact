import AppKit

// The engine's answers about the rows of a list that is selected as one text (LLP 1252.000 D4).

@MainActor func rowPlace(_ host: SessionView, _ row: UInt32) -> Int? {
  guard let session = host.session else { return nil }
  let place = appRowPlace(session, row)
  return place > 0 ? place - 1 : nil
}

@MainActor func rowCount(_ host: SessionView, _ list: UInt32) -> Int {
  host.session.map { appListRows($0, list, nil) } ?? 0
}

private final class FoundWords {
  let first: Int
  var rows: [[String]]
  init(_ rows: Range<Int>) {
    first = rows.lowerBound
    self.rows = Array(repeating: [], count: rows.count)
  }
}

/// The words of the paragraphs of each row, or nil if one of the rows cannot be read.
@MainActor func rowWords(_ host: SessionView, _ list: UInt32, _ rows: Range<Int>) -> [[String]]? {
  guard let session = host.session else { return nil }
  let found = FoundWords(rows)
  let whole = appRowWords(
    session, list, rows.lowerBound, rows.upperBound, Unmanaged.passUnretained(found).toOpaque()
  ) { context, row, whitespace, bytes, count in
    let found = Unmanaged<FoundWords>.fromOpaque(context!).takeUnretainedValue()
    let text = String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
    let words = normalizeMacWhitespace(text, whitespace: whitespace)
    if !words.isEmpty { found.rows[row - found.first].append(words) }
  }
  return whole ? found.rows : nil
}

@MainActor func holdRows(_ host: SessionView, _ list: UInt32) {
  if let session = host.session { appHoldRows(session, list) }
}

@MainActor func holdsRows(_ host: SessionView) -> Bool {
  host.session.map { appHoldsRows($0) } ?? false
}
