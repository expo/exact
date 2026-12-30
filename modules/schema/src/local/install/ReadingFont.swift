import CoreText

import enum ExactModules.ModuleCallError

#if os(iOS)
  import UIKit
  typealias BodyFont = UIFont
  typealias ReadingHost = UIView
#else
  import AppKit
  typealias BodyFont = NSFont
  typealias ReadingHost = NSView
#endif

struct ReadingFont: Equatable {
  private var families: [String] = []
  private var size: ReadingSize?
  var lang: String?
  var followsBody: Bool { size == nil || size?.reference != nil }

  init() {}

  init(family: String?, size: String?, lang: String?) throws {
    families = try family.map(readingFamilies) ?? []
    self.size = try size.map(ReadingSize.init)
    self.lang = lang
  }

  @MainActor func resolve(in view: ReadingHost) -> BodyFont {
    #if os(iOS)
      let base = UIFont.preferredFont(forTextStyle: .body, compatibleWith: view.traitCollection)
    #else
      let base = NSFont.preferredFont(forTextStyle: .body)
    #endif
    guard size != nil || !families.isEmpty else { return base }
    let font = readingFont(families, size: size?.points ?? base.pointSize)
    #if os(iOS)
      if let reference = size?.reference {
        return UIFontMetrics(forTextStyle: reference).scaledFont(
          for: font, compatibleWith: view.traitCollection)
      }
    #endif
    return font
  }
}

private struct ReadingSize: Equatable {
  let points: CGFloat
  let reference: BodyFont.TextStyle?

  init(_ raw: String) throws {
    let value = raw.lowercased().trimmingCharacters(in: .whitespacesAndNewlines)
    let invalid = ModuleCallError.invalidArgument(
      field: "font-size", detail: "Use a positive px size or -exact-scaled(21px, -exact-headline).")
    var length = value
    if value.hasPrefix("-exact-scaled("), value.hasSuffix(")") {
      let parts = value.dropFirst("-exact-scaled(".count).dropLast().components(separatedBy: ",")
      let styles: [String: BodyFont.TextStyle] = [
        "-exact-large-title": .largeTitle, "-exact-title1": .title1, "-exact-title2": .title2,
        "-exact-title3": .title3, "-exact-headline": .headline, "-exact-subheadline": .subheadline,
        "-exact-body": .body, "-exact-callout": .callout, "-exact-footnote": .footnote,
        "-exact-caption1": .caption1, "-exact-caption2": .caption2,
      ]
      guard parts.count == 2,
        let style = styles[parts[1].trimmingCharacters(in: .whitespacesAndNewlines)]
      else { throw invalid }
      reference = style
      length = parts[0].trimmingCharacters(in: .whitespacesAndNewlines)
    } else {
      reference = nil
    }
    let number = length.dropLast(2)
    guard length.hasSuffix("px"), number.last != ".",
      number.utf8.allSatisfy({ (48...57).contains($0) || $0 == 46 }),
      let size = Double(number), size.isFinite, size > 0
    else { throw invalid }
    points = size
  }
}

private func readingFamilies(_ raw: String) throws -> [String] {
  let trim = CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "\"'"))
  let names = raw.components(separatedBy: ",").map { $0.trimmingCharacters(in: trim) }
    .filter { !$0.isEmpty }
  let reserved = [
    "inherit", "initial", "revert", "revert-layer", "unset", "serif", "sans-serif", "monospace",
    "system-ui", "cursive", "fantasy", "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded",
    "emoji", "math", "fangsong",
  ]
  if names.isEmpty || names.contains(where: { reserved.contains($0.lowercased()) }) {
    throw ModuleCallError.invalidArgument(
      field: "font-family",
      detail: "List installed font names separated by commas. Received \(raw).")
  }
  return names
}

private func readingFont(_ families: [String], size: CGFloat) -> BodyFont {
  for name in families {
    let descriptor = CTFontDescriptorCreateWithAttributes(
      [kCTFontFamilyNameAttribute: name, kCTFontTraitsAttribute: [kCTFontWeightTrait: 0]]
        as CFDictionary)
    let candidate = CTFontCreateWithFontDescriptor(descriptor, size, nil)
    // Core Text substitutes a different family when the requested one is missing.
    if (CTFontCopyFamilyName(candidate) as String).caseInsensitiveCompare(name) == .orderedSame {
      return candidate as BodyFont
    }
    if let face = BodyFont(name: name, size: size) { return face }
  }
  return .systemFont(ofSize: size)
}
