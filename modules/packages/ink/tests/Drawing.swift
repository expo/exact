import ExactAppModules

#if os(macOS)
  import AppKit
#else
  import PencilKit
  import UIKit
#endif

@main
struct Drawing {
  @MainActor static func main() throws {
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
    var props = ["strokes": lines, "undoVersion": "2"]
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
    props["strokes"] = lines
    listener.destroy()
    let restored = try factory.create(module: module, props: props, events: sink)
    let copy = restored.view as! InkPad
    copy.frame = CGRect(x: 0, y: 0, width: 400, height: 200)
    let ink = copy.ink!
    precondition(
      ink.strokes[0].points == [
        InkPoint(x: 0.25, y: 0.25), InkPoint(x: 0.5, y: 0.25), InkPoint(x: 1, y: 0.25),
      ])
    #if os(iOS)
      copy.layoutIfNeeded()
      precondition(copy.drawing.strokes.first!.path.first!.location == CGPoint(x: 100, y: 50))
      copy.delegate?.canvasViewDidBeginUsingTool?(copy)
      copy.drawing = PKDrawing(strokes: copy.drawing.strokes + [stroke])
      copy.delegate?.canvasViewDrawingDidChange?(copy)
      copy.delegate?.canvasViewDidEndUsingTool?(copy)
      precondition(names == ["strokeBegan", "strokeEnded", "strokeBegan", "strokeEnded"])
    #endif
    names = []
    props["strokes"] = lines
    props["inkColor"] = "#ff0000"
    props["recolorVersion"] = "1"
    try restored.setProps(props)
    precondition(ink.strokes.allSatisfy { $0.color == "#ff0000" })
    props["strokes"] = lines
    let count = ink.strokes.count
    props["undoVersion"] = "3"
    try restored.setProps(props)
    precondition(ink.strokes.count == count - 1)
    props["strokes"] = lines
    props["clearVersion"] = "1"
    try restored.setProps(props)
    props["strokes"] = lines
    try restored.setProps(props)
    precondition(ink.strokes.isEmpty && names == ["edited", "edited", "edited"])
    restored.destroy()
    print("passed")
  }
}
