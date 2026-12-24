import AVFoundation
import AppKit
import ExactAppModules
import Network
import VideoToolbox
import os

@MainActor
private func until(_ condition: () -> Bool, line: UInt = #line) {
  let end = Date(timeIntervalSinceNow: 10)
  while !condition() {
    precondition(Date() < end, "Timed out at line \(line)")
    if let event = NSApp.nextEvent(
      matching: .any, until: Date(timeIntervalSinceNow: 0.02), inMode: .default, dequeue: true)
    {
      NSApp.sendEvent(event)
    }
  }
}

@MainActor
private final class Server {
  let listener: NWListener
  var clients: [NWConnection] = []
  var url: String { "http://127.0.0.1:\(listener.port!.rawValue)/frames" }

  init() throws {
    let tcp = NWParameters.tcp
    tcp.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
    listener = try NWListener(using: tcp)
    listener.newConnectionHandler = { [weak self] connection in
      connection.start(queue: .main)
      connection.receive(minimumIncompleteLength: 1, maximumLength: 8192) { data, _, _, _ in
        guard let data, data.starts(with: "GET /frames ".utf8) else { return }
        MainActor.assumeIsolated { self?.clients.append(connection) }
      }
    }
    listener.start(queue: .main)
    until { self.listener.port != nil }
  }

  func begin(_ index: Int, type: String) {
    until { self.clients.count >= index }
    send(Data("HTTP/1.1 200 OK\r\nContent-Type: \(type)\r\nConnection: close\r\n\r\n".utf8))
  }

  func send(_ data: Data) {
    clients.last!.send(content: data, completion: .idempotent)
  }

  func stop() {
    listener.cancel()
    for client in clients { client.cancel() }
  }
}

private func picture(_ width: Int, _ height: Int) -> CGImage {
  let context = CGContext(
    data: nil, width: width, height: height, bitsPerComponent: 8,
    bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
    bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
  for (index, color) in [0x19344a, 0x257978, 0x68c1ae, 0xfdd471, 0xef735a].enumerated() {
    context.setFillColor(
      red: CGFloat(color >> 16) / 255, green: CGFloat((color >> 8) & 255) / 255,
      blue: CGFloat(color & 255) / 255, alpha: 1)
    context.fill(CGRect(x: width * index / 5, y: 0, width: width, height: height))
  }
  return context.makeImage()!
}

private func jpeg(_ width: Int, _ height: Int) -> Data {
  let bitmap = NSBitmapImageRep(cgImage: picture(width, height))
  let data = bitmap.representation(using: .jpeg, properties: [:])!
  return Data("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: \(data.count)\r\n\r\n".utf8)
    + data + Data("\r\n".utf8)
}

private func record(_ tag: UInt8, _ data: Data) -> Data {
  withUnsafeBytes(of: UInt32(data.count + 1).bigEndian) { Data($0) } + Data([tag]) + data
}

private func avcc(_ width: Int, _ height: Int) throws -> Data {
  var encoder: VTCompressionSession?
  precondition(
    VTCompressionSessionCreate(
      allocator: nil, width: Int32(width), height: Int32(height),
      codecType: kCMVideoCodecType_H264, encoderSpecification: nil, imageBufferAttributes: nil,
      compressedDataAllocator: nil, outputCallback: nil, refcon: nil,
      compressionSessionOut: &encoder) == noErr)
  let session = encoder!
  defer { VTCompressionSessionInvalidate(session) }
  var buffer: CVPixelBuffer?
  precondition(
    CVPixelBufferCreate(
      nil, width, height, kCVPixelFormatType_32BGRA,
      nil, &buffer) == kCVReturnSuccess)
  CIContext().render(CIImage(cgImage: picture(width, height)), to: buffer!)
  let output = OSAllocatedUnfairLock(initialState: Data())
  precondition(
    VTCompressionSessionEncodeFrame(
      session, imageBuffer: buffer!, presentationTimeStamp: .zero,
      duration: .invalid, frameProperties: nil, infoFlagsOut: nil
    ) { status, _, sample in
      precondition(status == noErr)
      let extensions = CMFormatDescriptionGetExtensions(sample!.formatDescription!)! as NSDictionary
      let atoms =
        extensions[kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms] as! NSDictionary
      let block = sample!.dataBuffer!
      var bytes = Data(count: block.dataLength)
      try! bytes.withUnsafeMutableBytes { try block.copyDataBytes(to: $0) }
      let packet = record(1, atoms["avcC"] as! Data) + record(2, bytes)
      output.withLock { $0 = packet }
    } == noErr)
  precondition(
    VTCompressionSessionCompleteFrames(session, untilPresentationTimeStamp: .invalid) == noErr)
  return output.withLock { $0 }
}

@main
@MainActor
struct Playback {
  static func checkFraming() throws {
    precondition(VideoSource("http://example.org", format: "avcc") == nil)
    precondition(VideoSource("https://example.org", format: "unknown") == nil)
    var reader = FrameReader(jpeg: true)
    let image = Data([0xff, 0xd8, 0xff, 0xe1, 0, 6, 0xff, 0xd8, 0xff, 0xd9, 0xff, 0xd9])
    var images: [Data] = []
    for byte in image + image {
      try reader.append(Data([byte])) { images.append($0.bytes) }
    }
    precondition(images == [image, image])
    for invalid in [Data([0, 0, 0, 0]), Data([0xff, 0xff, 0xff, 0xff]), record(3, Data([1]))] {
      var reader = FrameReader(jpeg: false)
      do {
        try reader.append(invalid) { _ in preconditionFailure("accepted invalid unit") }
        preconditionFailure("accepted invalid record")
      } catch VideoFailure.malformed {}
    }
  }

  // Hold the consumer until the producer has finished. Only the final picture may survive.
  private static func checkBackpressure(_ server: Server, _ landscape: Data) throws {
    let stream = VideoStream(VideoSource(server.url, format: "avcc")!)
    server.begin(6, type: "application/octet-stream")
    for _ in 0..<12 { server.send(landscape) }
    let portrait = try avcc(192, 320)
    server.clients.last!.send(
      content: portrait, contentContext: .finalMessage, isComplete: true, completion: .idempotent)
    var received: [CGSize] = []
    var finished = false
    Task {
      await stream.decode.value
      for await frame in stream.frames { received.append(frame.size) }
      finished = true
    }
    until { finished }
    precondition(received == [CGSize(width: 192, height: 320)])
  }

  static func checkInput(
    _ screen: VideoSurface, _ player: ExactNativeInstance,
    _ props: [String: String], _ events: () -> [VideoInput]
  ) throws {
    let window = screen.window!
    func mouse(_ type: NSEvent.EventType, _ x: CGFloat, _ y: CGFloat) -> NSEvent {
      NSEvent.mouseEvent(
        with: type, location: screen.convert(CGPoint(x: x, y: y), to: nil),
        modifierFlags: [], timestamp: 1, windowNumber: window.windowNumber, context: nil,
        eventNumber: 1, clickCount: 1, pressure: 1)!
    }
    func key(_ type: NSEvent.EventType) -> NSEvent {
      NSEvent.keyEvent(
        with: type, location: .zero, modifierFlags: .shift, timestamp: 1,
        windowNumber: window.windowNumber, context: nil, characters: "A",
        charactersIgnoringModifiers: "a", isARepeat: false, keyCode: 0)!
    }
    precondition(!screen.acceptsFirstResponder)
    precondition(
      LoopbackRelay(source: "https://example.org/frames", token: UUID().uuidString, failure: {})
        == nil)
    precondition(
      LoopbackRelay(source: "http://127.0.0.1:8090/frames", token: nil, failure: {}) == nil)
    var active = props
    active["interactive"] = "true"
    try player.setProps(active)
    for scale: CGFloat in [1, 2] {
      screen.layer!.contentsScale = scale
      screen.mouseDown(with: mouse(.leftMouseDown, 120, 80))
      precondition(window.firstResponder === screen)
      let down = events().last!
      precondition(down.kind == "pointerdown" && down.x == 0.25 && down.y == 0.25)
      screen.mouseDragged(with: mouse(.leftMouseDragged, 240, 240))
      precondition(events().last!.kind == "pointermove" && events().last!.y == 0.75)
      screen.mouseUp(with: mouse(.leftMouseUp, 520, -20))
      precondition(
        events().last!.kind == "pointerup" && events().last!.x == 1 && events().last!.y == 0)
    }
    let wheel = CGEvent(
      scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2,
      wheel1: -12, wheel2: 4, wheel3: 0)!
    wheel.location = CGPoint(x: 120, y: NSScreen.screens[0].frame.height - 240)
    screen.scrollWheel(with: NSEvent(cgEvent: wheel)!)
    precondition(events().last!.kind == "scroll" && events().last!.dy < 0 && events().last!.dx > 0)
    screen.keyDown(with: key(.keyDown))
    precondition(
      events().last!.kind == "keydown" && events().last!.text == "A"
        && events().last!.modifiers == 1)
    screen.keyUp(with: key(.keyUp))
    precondition(events().last!.kind == "keyup")
    for (degrees, x, y) in [(90, 0.25, 0.75), (180, 0.75, 0.75), (270, 0.75, 0.25)] {
      active["rotation"] = String(degrees)
      try player.setProps(active)
      let swap = degrees != 180
      let expected = swap ? CGFloat(240 - 320.0 / 6.0) : 120
      let count = events().count
      if swap {
        screen.mouseDown(with: mouse(.leftMouseDown, 10, 80))
        precondition(events().count == count)
      }
      screen.mouseDown(with: mouse(.leftMouseDown, expected, 80))
      let down = events().last!
      precondition(down.kind == "pointerdown" && abs(down.x - x) < 0.001 && abs(down.y - y) < 0.001)
      screen.mouseUp(with: mouse(.leftMouseUp, expected, 80))
    }
    screen.mouseDown(with: mouse(.leftMouseDown, 240, 160))
    screen.keyDown(with: key(.keyDown))
    window.makeFirstResponder(nil)
    precondition(events().suffix(3).map(\.kind) == ["pointercancel", "keyup", "blur"])
    try player.setProps(props)
    precondition(!screen.acceptsFirstResponder)
  }

  static func main() throws {
    _ = NSApplication.shared
    NSApp.finishLaunching()
    weak var screen: VideoSurface?
    try autoreleasepool {
      try checkFraming()
      let server = try Server()
      defer { server.stop() }
      let window = NSWindow(
        contentRect: NSRect(x: 50, y: 50, width: 480, height: 320),
        styleMask: [.borderless], backing: .buffered, defer: false)
      window.isReleasedWhenClosed = false
      defer { window.close() }
      var inputs: [VideoInput] = []
      var sizes: [CGSize] = []
      var stalls: [String] = []
      let events = ExactNativeEvents(
        emit: { _, text in
          let event = try! JSONSerialization.jsonObject(with: Data(text.utf8)) as! [String: Any]
          let payload = (event["args"] as! [Any]).first!
          switch event["exact:event"] as! String {
          case "interaction":
            inputs.append(
              try! JSONDecoder().decode(
                VideoInput.self, from: JSONSerialization.data(withJSONObject: payload)))
          case "playing":
            let size = payload as! [String: Int]
            sizes.append(CGSize(width: size["width"]!, height: size["height"]!))
          case "stalled": stalls.append(payload as! String)
          default: preconditionFailure(text)
          }
        }, onIntrinsicSize: { _ in })
      let context = ExactModuleContext()
      let module = LiveVideoModule(context: context)
      var props = [
        "source": server.url, "format": "mjpeg", "paused": "false",
        "rotation": "0", "description": "Test pattern",
      ]
      var player: ExactNativeInstance? = try LiveVideoModule.views["live-video"]!.create(
        module: module, props: props, events: events)
      screen = player!.view as? VideoSurface
      precondition(screen!.accessibilityLabel() == "Test pattern")
      window.contentView = screen
      window.orderFrontRegardless()
      let mime = "multipart/x-mixed-replace; boundary=frame"
      server.begin(1, type: mime)
      let first = jpeg(240, 160)
      server.send(first.prefix(49))
      server.send(first.dropFirst(49) + first)
      until { !sizes.isEmpty }
      precondition(sizes == [CGSize(width: 240, height: 160)])
      let layer = screen!.layer!.sublayers!.first as! AVSampleBufferDisplayLayer
      if #available(macOS 14.4, *) { until { layer.isReadyForDisplay } }
      try checkInput(screen!, player!, props) { inputs }
      server.send(jpeg(160, 240) + jpeg(160, 240))
      until { sizes.last == CGSize(width: 160, height: 240) }
      server.clients.last?.cancel()
      until { stalls.count == 1 }
      server.begin(2, type: mime)
      server.send(first + first)
      until { sizes.count == 3 }
      screen!.isHidden = true
      precondition(screen!.videoSize == .zero)
      screen!.isHidden = false
      server.begin(3, type: mime)
      server.send(first + first)
      until { sizes.count == 4 }
      props["format"] = "avcc"
      try player!.setProps(props)
      server.begin(4, type: "application/octet-stream")
      let landscape = try avcc(320, 192)
      server.send(landscape.prefix(2))
      server.send(landscape.dropFirst(2))
      until { sizes.last == CGSize(width: 320, height: 192) }
      server.send(try avcc(192, 320))
      until { sizes.last == CGSize(width: 192, height: 320) }
      until { stalls.count == 2 }
      precondition(stalls.last == "No video for three seconds")
      server.begin(5, type: "application/octet-stream")
      server.send(landscape)
      until { sizes.last == CGSize(width: 320, height: 192) }
      props["paused"] = "true"
      try player!.setProps(props)
      precondition(screen!.videoSize == .zero)
      try checkBackpressure(server, landscape)
      player?.destroy()
      player = nil
      window.contentView = nil
      context.close()
    }
    until { screen == nil }
  }
}
