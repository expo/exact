#if canImport(UIKit)
  import UIKit
  typealias FieldFace = UIFont
#else
  import AppKit
  typealias FieldFace = NSFont
#endif

func fieldSpans(_ wire: String) -> [ExactSceneFieldSpan]? {
  let width = MemoryLayout<ExactSceneFieldSpan>.stride
  guard let data = Data(base64Encoded: wire), data.count.isMultiple(of: width) else { return nil }
  return data.withUnsafeBytes { bytes in
    stride(from: 0, to: bytes.count, by: width).map {
      bytes.loadUnaligned(fromByteOffset: $0, as: ExactSceneFieldSpan.self)
    }
  }
}

extension ExactSceneFieldSpan {
  var range: NSRange { NSRange(location: Int(start), length: Int(end) - Int(start)) }

  @MainActor func paint(
    _ colour: (UInt32, UInt32) -> Any, _ add: (NSAttributedString.Key, Any) -> Void
  ) {
    if flags & 1 != 0 { add(.foregroundColor, colour(light, dark)) }
    if flags & 2 != 0 { add(.backgroundColor, colour(background_light, background_dark)) }
    if flags & 8 != 0 { add(.underlineStyle, NSUnderlineStyle.single.rawValue) }
    if flags & 16 != 0 { add(.strikethroughStyle, NSUnderlineStyle.single.rawValue) }
  }
}

extension NSTextLayoutManager {
  @MainActor func paintField(
    _ spans: [ExactSceneFieldSpan], _ length: Int, _ fragment: NSTextRange?,
    _ colour: (UInt32, UInt32) -> Any
  ) {
    guard let content = textContentManager else { return }
    let origin = content.documentRange.location
    for span in spans {
      let end = min(Int(span.end), length)
      guard Int(span.start) < end,
        let a = content.location(origin, offsetBy: Int(span.start)),
        let b = content.location(origin, offsetBy: end),
        var range = NSTextRange(location: a, end: b)
      else { continue }
      if let fragment {
        guard let part = range.intersection(fragment) else { continue }
        range = part
      }
      span.paint(colour) { key, value in
        addRenderingAttribute(key, value: value, for: range)
      }
    }
  }
}

/// Confirming the same candidate can skip both edit and selection callbacks.
@MainActor enum FieldPaintCompletion {
  private static let key = unsafeBitCast(FieldPaintCompletion.self, to: UnsafeRawPointer.self)

  static func observer(_ editor: AnyObject) -> CFRunLoopObserver? {
    objc_getAssociatedObject(editor, key).map { $0 as! CFRunLoopObserver }
  }

  static func cancel(_ editor: AnyObject) {
    if let previous = observer(editor) {
      CFRunLoopObserverInvalidate(previous)
      objc_setAssociatedObject(editor, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  static func watch<Editor: AnyObject>(
    _ editor: Editor, marked: @escaping (Editor) -> Bool, repaint: @escaping (Editor) -> Void
  ) {
    guard objc_getAssociatedObject(editor, key) == nil else { return }
    let observer = CFRunLoopObserverCreateWithHandler(
      nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 0
    ) { [weak editor] observer, _ in
      guard let editor else { return CFRunLoopObserverInvalidate(observer) }
      guard !marked(editor) else { return }
      cancel(editor)
      repaint(editor)
    }
    objc_setAssociatedObject(editor, key, observer, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
  }
}

/// Resolve the weight by family. Copying the descriptor can pin the old PostScript face.
private func fieldFace(_ base: FieldFace, _ flags: UInt32) -> FieldFace {
  var font = base as CTFont
  let weight = flags >> 10
  if weight != 0 {
    let weights: [FieldFace.Weight] = [
      .ultraLight, .thin, .light, .regular, .medium, .semibold, .bold, .heavy, .black,
    ]
    let index = min(8, max(0, CGFloat(weight) / 100 - 1))
    let low = weights[Int(index)].rawValue
    let high = weights[min(8, Int(index) + 1)].rawValue
    let descriptor = CTFontDescriptorCreateWithAttributes(
      [
        kCTFontFamilyNameAttribute: CTFontCopyFamilyName(font),
        kCTFontTraitsAttribute: [kCTFontWeightTrait: low + (high - low) * (index - floor(index))],
      ] as CFDictionary)
    font = CTFontCreateWithFontDescriptor(descriptor, base.pointSize, nil)
  }
  let style = flags & 768
  let italic = style == 0 ? CTFontGetSymbolicTraits(base).contains(.traitItalic) : style == 512
  return
    (CTFontCreateCopyWithSymbolicTraits(font, 0, nil, italic ? .traitItalic : [], .traitItalic)
    ?? font) as FieldFace
}

/// Only a changed font should invalidate a paragraph. Compare against the runs TextKit
/// moved with the edit, including any characters that inherited the preceding font.
@MainActor func applyFieldFonts(
  _ storage: NSTextStorage, _ base: FieldFace, _ spans: [ExactSceneFieldSpan],
  resolve: (UInt32, UInt32?) -> FieldFace? = { _, _ in nil }
) {
  func runFace(_ flags: UInt32) -> FieldFace {
    let style = (flags >> 8) & 3
    let weight = flags >> 10
    let face = resolve(weight, style == 0 ? nil : style - 1) ?? fieldFace(base, flags)
    // Keep the field's other axes when a face change resets them to their defaults.
    guard var axes = CTFontCopyVariation(base) as? [NSNumber: NSNumber] else { return face }
    if weight != 0 { axes.removeValue(forKey: 0x7767_6874) }  // wght
    if style != 0 {
      axes.removeValue(forKey: 0x6974_616C)  // ital
      axes.removeValue(forKey: 0x736C_6E74)  // slnt
    }
    guard !axes.isEmpty else { return face }
    let current = CTFontCopyVariation(face) as? [NSNumber: NSNumber] ?? [:]
    axes.merge(current) { value, _ in value }
    let descriptor = CTFontDescriptorCreateWithAttributes(
      [kCTFontVariationAttribute: axes] as CFDictionary)
    return CTFontCreateCopyWithAttributes(face, 0, nil, descriptor) as FieldFace
  }

  var events: [Int: [Int]] = [storage.length: []]
  for (i, span) in spans.enumerated() where span.flags >= 256 {
    guard span.start < span.end, Int(span.end) <= storage.length else { continue }
    events[Int(span.start), default: []].append(i)
    events[Int(span.end), default: []].append(i)
  }
  var styles = IndexSet()
  var weights = IndexSet()
  var faces: [UInt32: FieldFace] = [0: base]
  var start = 0
  for end in events.keys.sorted() {
    if end > start {
      let style = styles.last.map { spans[$0].flags & 768 } ?? 0
      let weight = weights.last.map { spans[$0].flags & ~1023 } ?? 0
      let flags = style | weight
      let face = faces[flags] ?? runFace(flags)
      faces[flags] = face
      let range = NSRange(location: start, length: end - start)
      storage.enumerateAttribute(.font, in: range) { current, part, _ in
        if current as? FieldFace != face { storage.addAttribute(.font, value: face, range: part) }
      }
    }
    for i in events[end]! {
      if spans[i].start == end {
        if spans[i].flags & 768 != 0 { styles.insert(i) }
        if spans[i].flags >= 1024 { weights.insert(i) }
      } else {
        styles.remove(i)
        weights.remove(i)
      }
    }
    start = end
  }
}

extension NSMutableAttributedString {
  @MainActor func paintSpans(
    _ spans: [ExactSceneFieldSpan], _ colour: (UInt32, UInt32) -> Any
  ) {
    for span in spans where span.start < span.end && Int(span.end) <= length {
      span.paint(colour) { key, value in addAttribute(key, value: value, range: span.range) }
    }
  }
}
