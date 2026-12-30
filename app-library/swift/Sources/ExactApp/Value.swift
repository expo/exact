// The plan's value encoding (LLP 1279.000 D3), matching `app-library/sdk/src/value.rs`.

import CExactLibrary

public enum Value: Equatable, Sendable {
  case number(Double)
  case bool(Bool)
  case text(String)
  case unit
  indirect case option(Value?)
  case list([Value])
  case record([Value])
  /// Owned IBSL v1 table bytes handed over to Exact without a copy via `EXACT_ANSWER_VIEW`
  /// and freed when Exact calls `drop_view`.
  case table([UInt8])
  /// Incoming turn `Table` handle passed through to Exact without a copy via `EXACT_ANSWER_HANDLE`.
  case tableHandle(UInt64)
  /// Incoming `Kept` table passed through to Exact without a copy via `EXACT_ANSWER_HANDLE`
  /// and released immediately afterwards in the same batch.
  case keptTable(Kept)

  public static let none: Value = .option(nil)

  public static func some(_ value: Value) -> Value {
    .option(value)
  }

  public static func passThrough(_ table: Table) -> Value {
    .tableHandle(table.handle)
  }

  public static func passThrough(_ kept: Kept) -> Value {
    .keptTable(kept)
  }

  public var text: String? {
    guard case .text(let value) = self else { return nil }
    return value
  }

  public var number: Double? {
    guard case .number(let value) = self else { return nil }
    return value
  }

  public var bool: Bool? {
    guard case .bool(let value) = self else { return nil }
    return value
  }

  internal var whole: UInt64? {
    guard case .number(let n) = self,
      n.isFinite, n >= 0, n < 9_007_199_254_740_992.0,
      n.rounded(.towardZero) == n
    else { return nil }
    return UInt64(n)
  }

  public func encode(into out: inout [UInt8]) throws {
    guard tryEncode(into: &out, depth: 0) else {
      throw ExactError.code("E_TOO_DEEP", "value exceeds maximum nesting depth")
    }
  }

  public func encoded() throws -> [UInt8] {
    var bytes: [UInt8] = []
    try encode(into: &bytes)
    return bytes
  }

  internal func tryEncode(into out: inout [UInt8], depth: Int) -> Bool {
    guard depth <= deepestNesting else { return false }
    switch self {
    case .number(let n):
      out.append(UInt8(EXACT_NUMBER))
      appendLittleEndian(n.bitPattern, to: &out)
      return true
    case .bool(let b):
      out.append(UInt8(EXACT_BOOL))
      out.append(b ? 1 : 0)
      return true
    case .text(let s):
      let utf8 = s.utf8
      appendCount(UInt8(EXACT_TEXT), utf8.count, to: &out)
      out.append(contentsOf: utf8)
      return true
    case .unit:
      out.append(UInt8(EXACT_UNIT))
      return true
    case .option(nil):
      out.append(UInt8(EXACT_NONE))
      return true
    case .option(let wrapped?):
      out.append(UInt8(EXACT_SOME))
      return wrapped.tryEncode(into: &out, depth: depth + 1)
    case .list(let items):
      return appendItems(UInt8(EXACT_LIST), items, depth: depth, to: &out)
    case .record(let items):
      return appendItems(UInt8(EXACT_RECORD), items, depth: depth, to: &out)
    case .table, .tableHandle, .keptTable:
      return false
    }
  }

  /// Reads exactly one value.
  public static func decode(_ bytes: UnsafeRawBufferPointer) -> Value? {
    var cursor = 0
    guard let value = readValue(bytes, cursor: &cursor, depth: 0), cursor == bytes.count else {
      return nil
    }
    return value
  }

  public static func decode(_ bytes: [UInt8]) -> Value? {
    bytes.withUnsafeBytes { decode($0) }
  }
}

/// The depth that Exact reads.
private let deepestNesting = 64

internal func appendLittleEndian(_ value: UInt32, to out: inout [UInt8]) {
  var le = value.littleEndian
  withUnsafeBytes(of: &le) { out.append(contentsOf: $0) }
}

internal func appendLittleEndian(_ value: UInt64, to out: inout [UInt8]) {
  var le = value.littleEndian
  withUnsafeBytes(of: &le) { out.append(contentsOf: $0) }
}

private func appendCount(_ tag: UInt8, _ length: Int, to out: inout [UInt8]) {
  precondition(length >= 0 && length <= Int(UInt32.max), "a value of at most 4 GB")
  out.append(tag)
  appendLittleEndian(UInt32(length), to: &out)
}

private func appendItems(_ tag: UInt8, _ items: [Value], depth: Int, to out: inout [UInt8]) -> Bool
{
  appendCount(tag, items.count, to: &out)
  for item in items {
    if !item.tryEncode(into: &out, depth: depth + 1) {
      return false
    }
  }
  return true
}

private func readByte(_ bytes: UnsafeRawBufferPointer, cursor: inout Int) -> UInt8? {
  guard cursor < bytes.count else { return nil }
  let byte = bytes[cursor]
  cursor += 1
  return byte
}

private func readUInt32(_ bytes: UnsafeRawBufferPointer, cursor: inout Int) -> Int? {
  guard bytes.count - cursor >= 4 else { return nil }
  let value = UInt32(littleEndian: bytes.loadUnaligned(fromByteOffset: cursor, as: UInt32.self))
  cursor += 4
  return Int(value)
}

private func readDouble(_ bytes: UnsafeRawBufferPointer, cursor: inout Int) -> Double? {
  guard bytes.count - cursor >= 8 else { return nil }
  let bits = UInt64(littleEndian: bytes.loadUnaligned(fromByteOffset: cursor, as: UInt64.self))
  cursor += 8
  return Double(bitPattern: bits)
}

private func readValue(_ bytes: UnsafeRawBufferPointer, cursor: inout Int, depth: Int) -> Value? {
  guard depth <= deepestNesting, let tag = readByte(bytes, cursor: &cursor) else {
    return nil
  }
  switch Int32(tag) {
  case Int32(EXACT_NUMBER):
    guard let n = readDouble(bytes, cursor: &cursor) else { return nil }
    return .number(n)
  case Int32(EXACT_BOOL):
    guard let b = readByte(bytes, cursor: &cursor) else { return nil }
    return .bool(b != 0)
  case Int32(EXACT_TEXT):
    guard let length = readUInt32(bytes, cursor: &cursor),
      bytes.count - cursor >= length
    else { return nil }
    let slice = UnsafeRawBufferPointer(rebasing: bytes[cursor..<(cursor + length)])
    cursor += length
    guard let text = String(validating: slice.bindMemory(to: UInt8.self), as: UTF8.self) else {
      return nil
    }
    return .text(text)
  case Int32(EXACT_UNIT):
    return .unit
  case Int32(EXACT_NONE):
    return .option(nil)
  case Int32(EXACT_SOME):
    guard let inner = readValue(bytes, cursor: &cursor, depth: depth + 1) else { return nil }
    return .option(inner)
  case Int32(EXACT_LIST), Int32(EXACT_RECORD):
    guard let count = readUInt32(bytes, cursor: &cursor),
      count <= bytes.count - cursor
    else { return nil }
    var items: [Value] = []
    items.reserveCapacity(count)
    for _ in 0..<count {
      guard let item = readValue(bytes, cursor: &cursor, depth: depth + 1) else {
        return nil
      }
      items.append(item)
    }
    return Int32(tag) == Int32(EXACT_LIST) ? .list(items) : .record(items)
  default:
    return nil
  }
}
