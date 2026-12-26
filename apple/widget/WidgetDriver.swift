// One settled frame of a widget's plan, as values that SwiftUI can draw (LLP 1126.000 D3).
import UIKit

/// A colour of the light and of the dark appearance, as packed RGBA.
struct WidgetColour: Equatable, Sendable {
  let light, dark: UInt32
}

struct WidgetParagraph: Sendable {
  let text: String
  let font: WidgetFont
  let colour: WidgetColour?
  let style: ExactSceneTextStyle?
  let time: WidgetTime?
}

/// A `time` that the system keeps, so that it goes on while no code runs.
enum WidgetTime: Sendable {
  case relative(Date)
  case timer(Date)
  case countdown(Date)
}

struct WidgetItem: Identifiable, Sendable {
  let id: UInt32
  let frame: CGRect
  let root: Bool
  let paint: ExactScenePaint?
  let paragraph: WidgetParagraph?
  let name: String
  let heading: Bool
}

struct WidgetRefusal: Error, CustomStringConvertible {
  let description: String
  init(_ message: String) { description = message }
}

private func string(_ read: (UnsafeMutablePointer<Int>) -> UnsafePointer<UInt8>?) -> String {
  var length = 0
  let bytes = read(&length)
  return String(decoding: UnsafeBufferPointer(start: bytes, count: length), as: UTF8.self)
}

private func row<Row>(_ snapshot: UnsafeRawPointer, _ node: UInt32, _ table: SceneTable) -> Row? {
  exact_snapshot_row(snapshot, node, UInt64(table.rawValue))?
    .assumingMemoryBound(to: Row.self).pointee
}

/// Lay out `plan` once at `date`.
func widgetFrame(plan: Data, size: CGSize, body: CGFloat, date: Date) throws -> [WidgetItem] {
  let handle = plan.withUnsafeBytes {
    exact_session_create_styled(
      $0.bindMemory(to: UInt8.self).baseAddress, $0.count, 1, Float(size.width),
      Float(size.height), Float(body), measureWidgetText, exact_links_create_deferred())
  }
  guard let session = handle else { throw WidgetRefusal("Cannot open the widget's plan.") }
  defer { exact_session_free(session) }
  let refusal = { WidgetRefusal(string { exact_session_error(session, $0) }) }
  let offset = Double(TimeZone.current.secondsFromGMT(for: date)) / 60
  guard exact_watch_time(session, date.timeIntervalSince1970 * 1000, offset),
    exact_session_open(session, "/", 1), let revision = exact_session_take(session)
  else { throw refusal() }
  defer { exact_revision_release(revision) }
  guard let snapshot = exact_snapshot_create() else { throw refusal() }
  defer { exact_snapshot_free(snapshot) }
  guard exact_snapshot_apply(snapshot, revision) else {
    throw WidgetRefusal(string { exact_snapshot_error(snapshot, $0) })
  }
  return try items(session, snapshot, body)
}

private func items(
  _ session: UnsafeMutableRawPointer, _ snapshot: UnsafeMutableRawPointer, _ body: CGFloat
) throws -> [WidgetItem] {
  let drawn = [
    SceneTable.text, .label, .authored, .font, .paint, .textcolour, .heading, .textstyle,
  ].reduce(UInt64(0)) { $0 | 1 << UInt64($1.rawValue) }
  var count = 0
  let all = UnsafeBufferPointer(start: exact_snapshot_all(snapshot, &count), count: count)
  var origins: [UInt32: CGPoint] = [:]
  return try all.map { id in
    let node = exact_snapshot_node(snapshot, id).pointee
    let kind = SceneKind(rawValue: node.kind)
    let rows = exact_snapshot_node_table_mask(snapshot, id)
    guard rows & ~drawn == 0, kind == .box || kind == .text else {
      throw WidgetRefusal("The widget does not draw node \(id) (kind \(node.kind), rows \(rows)).")
    }
    let parent = UInt32(exactly: exact_snapshot_parent(snapshot, id))
    let origin = parent.flatMap { origins[$0] } ?? .zero
    let frame = node.frame.offsetBy(dx: origin.x, dy: origin.y)
    origins[id] = frame.origin
    var paragraph: WidgetParagraph?
    if kind == .text {
      let style: ExactSceneTextStyle? = row(snapshot, id, .textstyle)
      let colour: ExactSceneTextColour? = row(snapshot, id, .textcolour)
      let size = exact_snapshot_font(snapshot, id)?.pointee.size
      paragraph = WidgetParagraph(
        text: string { exact_snapshot_text(snapshot, id, $0) },
        font: WidgetFont(
          size: size.map { CGFloat($0) } ?? body, weight: style?.weight ?? 0,
          family: style?.family ?? 0,
          italic: style?.slant == SceneKernelFontStyle.italic.rawValue,
          tabular: style?.numeric == SceneKernelFontVariantNumeric.tabularnums.rawValue),
        colour: colour.map { WidgetColour(light: $0.light, dark: $0.dark) }, style: style,
        time: time(session, id))
    }
    return WidgetItem(
      id: id, frame: frame, root: parent == nil, paint: row(snapshot, id, .paint),
      paragraph: paragraph, name: string { exact_snapshot_name(snapshot, id, $0) },
      heading: exact_snapshot_role(snapshot, id) == SceneRole.heading.rawValue)
  }
}

private func time(_ session: UnsafeMutableRawPointer, _ node: UInt32) -> WidgetTime? {
  var instant = 0.0
  let kind = exact_widget_time(session, node, &instant)
  let date = Date(timeIntervalSince1970: instant / 1000)
  switch kind {
  case 1: return .relative(date)
  case 2: return .timer(date)
  case 3: return .countdown(date)
  default: return nil
  }
}
