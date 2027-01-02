import ExactAppModules

#if os(macOS)
  import AppKit

  private final class Stylus: NSEvent {
    override var subtype: EventSubtype { .tabletPoint }
    override var locationInWindow: CGPoint { CGPoint(x: 60, y: 75) }
  }
#else
  import PencilKit
  import UIKit
#endif

@main
struct Drawing {
  @MainActor static func main() throws {
    var failures = [String]()
    var names = [String]()
    var lines = "[]"
    let sink = ExactNativeEvents(
      emit: { _, text in
        let event = try! JSONSerialization.jsonObject(with: Data(text.utf8)) as! [String: Any]
        names.append(event["exact:event"] as! String)
        if let drawing = (event["args"] as? [[String: Any]])?.first {
          let strokes = drawing["strokes"] as! [[String: Any]]
          precondition(strokes.count == drawing["count"] as! Int)
          lines = String(
            decoding: try! JSONSerialization.data(withJSONObject: strokes), as: UTF8.self)
        }
      }, onIntrinsicSize: { _ in })
    let module = ExactInkModule(context: ExactModuleContext())
    let factory = ExactInkModule.views.values.first!
    let size = CGRect(x: 0, y: 0, width: 200, height: 100)
    var props = ["strokes": lines, "undoVersion": "2", "inkColor": "#+12345"]
    let listener = try factory.create(module: module, props: props, events: sink)
    let pad = listener.view as! InkPad
    pad.frame = size
    #if os(macOS)
      _ = NSApplication.shared
      let window = NSWindow(
        contentRect: size, styleMask: .borderless, backing: .buffered, defer: false)
      window.contentView = pad
      window.orderFront(nil)
      defer { window.orderOut(nil) }
      for (type, x) in [
        (NSEvent.EventType.leftMouseDown, 50), (.leftMouseDragged, 100), (.leftMouseUp, 220),
      ] {
        let event = NSEvent.mouseEvent(
          with: type, location: CGPoint(x: x, y: 75), modifierFlags: [], timestamp: 0,
          windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1,
          pressure: 1)!
        window.sendEvent(event)
      }
    #else
      if listener.contentScrollView != nil { failures.append("navigation") }
      precondition(pad.delegate != nil && pad.delegate !== pad)
      pad.layoutIfNeeded()
      let layer = UIView()
      layer.backgroundColor = .white
      pad.addSubview(layer)
      pad.setNeedsLayout()
      pad.layoutIfNeeded()
      precondition(
        !pad.isOpaque && !layer.isOpaque && layer.backgroundColor == .clear && !pad.isScrollEnabled)
      let line = InkStroke(
        points: [InkPoint(x: 0.25, y: 0.25), InkPoint(x: 0.5, y: 0.25), InkPoint(x: 1, y: 0.25)],
        color: "#000000", width: 3, tool: .pen)
      let samples = line.points.map {
        PKStrokePoint(
          location: $0.position(in: size.size), timeOffset: $0.x, size: CGSize(width: 3, height: 3),
          opacity: 1, force: 1, azimuth: 0, altitude: 1)
      }
      let stroke = PKStroke(
        ink: PKInk(.pen, color: .black),
        path: PKStrokePath(controlPoints: samples, creationDate: Date()))
      pad.delegate?.canvasViewDidBeginUsingTool?(pad)
      pad.delegate?.canvasViewDidEndUsingTool?(pad)
      pad.drawing = PKDrawing(strokes: [stroke])
      pad.delegate?.canvasViewDrawingDidChange?(pad)
      pad.delegate?.canvasViewDrawingDidChange?(pad)
    #endif
    precondition(names == ["strokeBegan", "strokeEnded"])
    if !lines.contains("#000000") || pad.ink!.style.rgb != 0 { failures.append("color") }
    let first = lines
    props["drawingPolicy"] = "pencilOnly"
    props["tool"] = "marker"
    props["inkWidth"] = "7"
    try listener.setProps(props)
    names = []
    #if os(macOS)
      let mouse = NSEvent.mouseEvent(
        with: .leftMouseDown, location: .zero, modifierFlags: [], timestamp: 0,
        windowNumber: window.windowNumber, context: nil, eventNumber: 2, clickCount: 1, pressure: 1)!
      pad.mouseDown(with: mouse)
      if !names.isEmpty { failures.append("mouse") }
      let pen = Stylus()
      pad.mouseDown(with: pen)
      pad.mouseUp(with: pen)
    #else
      let marker = pad.tool as! PKInkingTool
      if pad.drawingPolicy != .pencilOnly || marker.inkType != .marker
        || marker.width != PKInkingTool(.marker, color: .black, width: 7).width
      {
        failures.append("marker \(pad.drawingPolicy.rawValue) \(marker.inkType) \(marker.width)")
      }
      pad.delegate?.canvasViewDidBeginUsingTool?(pad)
      pad.delegate?.canvasViewDidEndUsingTool?(pad)
    #endif
    props["tool"] = "pencil"
    props["inkWidth"] = "-1"
    try listener.setProps(props)
    #if os(macOS)
      pad.mouseDown(with: pen)
      pad.mouseUp(with: pen)
    #else
      let pencil = pad.tool as! PKInkingTool
      if pencil.inkType != .pencil { failures.append("pencil") }
      pad.delegate?.canvasViewDidBeginUsingTool?(pad)
      pad.delegate?.canvasViewDidEndUsingTool?(pad)
      pad.drawing = PKDrawing(strokes: [
        stroke, PKStroke(ink: marker.ink, path: stroke.path),
        PKStroke(ink: pencil.ink, path: stroke.path),
      ])
      pad.delegate?.canvasViewDrawingDidChange?(pad)
      if names != ["strokeBegan", "strokeBegan", "strokeEnded", "strokeEnded"] {
        failures.append("rapid")
      }
      names = []
      pad.delegate?.canvasViewDidBeginUsingTool?(pad)
      pad.delegate?.canvasViewDidEndUsingTool?(pad)
      if names != ["strokeBegan"] { failures.append("duplicate") }
    #endif
    if pad.ink!.strokes.map(\.tool) != [.pen, .marker, .pencil]
      || pad.ink!.strokes.map(\.width) != [3, 7, 0.1]
    {
      failures.append("brush")
    }
    let latest = lines
    props["strokes"] = first
    props["inkColor"] = "#ff0000"
    props["recolorVersion"] = "1"
    try listener.setProps(props)
    if pad.ink!.strokes.map(\.color) != Array(repeating: "#ff0000", count: 3) {
      failures.append("pending")
    }
    props["strokes"] = latest
    try listener.setProps(props)
    if pad.ink!.strokes.last?.color != "#ff0000" { failures.append("echo") }
    props["tool"] = nil
    props["drawingPolicy"] = nil
    props["inkWidth"] = nil
    let empty = ##"{"points":[],"color":"#000000","tool":"pen","width":3}"##
    props["strokes"] = "[" + empty + "," + first.dropFirst()
    listener.destroy()
    let restored = try factory.create(module: module, props: props, events: sink)
    let copy = restored.view as! InkPad
    copy.frame = CGRect(x: 0, y: 0, width: 400, height: 200)
    let ink = copy.ink!
    if ink.strokes.count != 1 { failures.append("empty") }
    precondition(
      ink.strokes.last!.points == [
        InkPoint(x: 0.25, y: 0.25), InkPoint(x: 0.5, y: 0.25), InkPoint(x: 1, y: 0.25),
      ])
    names = []
    #if os(iOS)
      copy.layoutIfNeeded()
      precondition(copy.drawing.strokes.first!.path.first!.location == CGPoint(x: 100, y: 50))
      props["inkWidth"] = "10"
      try restored.setProps(props)
      copy.delegate?.canvasViewDidBeginUsingTool?(copy)
      copy.delegate?.canvasViewDidEndUsingTool?(copy)
      props["inkWidth"] = "4"
      try restored.setProps(props)
      names = []
      copy.delegate?.canvasViewDidBeginUsingTool?(copy)
      let path = PKStrokePath(controlPoints: samples, creationDate: Date())
      copy.drawing = PKDrawing(
        strokes: copy.drawing.strokes + [PKStroke(ink: stroke.ink, path: path)])
      copy.delegate?.canvasViewDrawingDidChange?(copy)
      copy.delegate?.canvasViewDidEndUsingTool?(copy)
      if ink.strokes.last?.width != 4 { failures.append("empty gesture width") }
      if names != ["strokeBegan", "strokeEnded"] { failures.append("completion") }
    #endif
    names = []
    props["strokes"] = String(first.dropLast()) + "," + first.dropFirst()
    props["recolorVersion"] = "2"
    props["undoVersion"] = "3"
    try restored.setProps(props)
    if ink.strokes.map(\.color) != ["#ff0000"] { failures.append("combined") }
    props["strokes"] = lines
    props["clearVersion"] = "1"
    try restored.setProps(props)
    props["strokes"] = lines
    try restored.setProps(props)
    precondition(ink.strokes.isEmpty && names == ["edited", "edited"])
    restored.destroy()
    print(failures.isEmpty ? "passed" : failures.joined(separator: ","))
  }
}
