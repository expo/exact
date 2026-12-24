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
    _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
  }
}

@MainActor
private final class PlaybackWindow: NSWindow {
  // Other windows and a locked display must not decide when this stream runs.
  var visibleToViewer = true {
    didSet {
      NotificationCenter.default.post(
        name: NSWindow.didChangeOcclusionStateNotification, object: self)
    }
  }
  override var occlusionState: NSWindow.OcclusionState { visibleToViewer ? .visible : [] }
}

@MainActor
private final class Server {
  let listener: NWListener
  var clients: [NWConnection] = []
  private var started = 0
  var url: String { "http://127.0.0.1:\(listener.port!.rawValue)/frames" }

  init() throws {
    let tcp = NWParameters.tcp
    tcp.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
    listener = try NWListener(using: tcp)
    listener.newConnectionHandler = { [weak self] connection in
      connection.start(queue: .main)
      connection.receive(minimumIncompleteLength: "GET /frames ".utf8.count, maximumLength: 8192) {
        data, _, _, _ in
        guard let data, data.starts(with: "GET /frames ".utf8) else { return }
        MainActor.assumeIsolated { self?.clients.append(connection) }
      }
    }
    listener.start(queue: .main)
    until { self.listener.port != nil }
  }

  func begin(type: String, line: UInt = #line) {
    started += 1
    until({ clients.count >= started }, line: line)
    precondition(clients.count == started)
    send(Data("HTTP/1.1 200 OK\r\nContent-Type: \(type)\r\nConnection: close\r\n\r\n".utf8))
  }

  func send(_ data: Data) {
    clients.last!.send(content: data, completion: .idempotent)
  }

  func expectDisconnect(line: UInt = #line) {
    var ended = false
    clients.last!.receiveMessage { _, _, final, error in
      MainActor.assumeIsolated { ended = final || error != nil }
    }
    until({ ended }, line: line)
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
  return bitmap.representation(using: .jpeg, properties: [:])!
}

private func multipart(_ data: Data) -> Data {
  return Data("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: \(data.count)\r\n\r\n".utf8)
    + data + Data("\r\n".utf8)
}

private func record(_ tag: UInt8, _ data: Data) -> Data {
  withUnsafeBytes(of: UInt32(data.count + 1).bigEndian) { Data($0) } + Data([tag]) + data
}

private func avcc(_ width: Int, _ height: Int) -> Data {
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
    VTSessionSetProperty(
      session, key: kVTCompressionPropertyKey_AllowFrameReordering, value: kCFBooleanFalse) == noErr
  )
  for index: Int64 in 0...1 {
    precondition(
      VTCompressionSessionEncodeFrame(
        session, imageBuffer: buffer!, presentationTimeStamp: CMTime(value: index, timescale: 30),
        duration: .invalid, frameProperties: nil, infoFlagsOut: nil
      ) { status, _, sample in
        precondition(status == noErr)
        let block = sample!.dataBuffer!
        var bytes = Data(count: block.dataLength)
        try! bytes.withUnsafeMutableBytes { try block.copyDataBytes(to: $0) }
        let packet: Data
        if sample!.sampleAttachments[0][.notSync] as? Bool == true {
          packet = record(3, bytes)
        } else {
          let extensions =
            CMFormatDescriptionGetExtensions(sample!.formatDescription!)! as NSDictionary
          let atoms =
            extensions[kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms]
            as! NSDictionary
          packet = record(1, atoms["avcC"] as! Data) + record(2, bytes)
        }
        output.withLock { $0 += packet }
      } == noErr)
  }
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
    // A comment precedes an APP1 thumbnail with its own end marker.
    let image = Data([
      0xff, 0xd8, 0xff, 0xfe, 0, 3, 42, 0xff, 0xe1, 0, 6, 0xff, 0xd8, 0xff, 0xd9, 0xff, 0xd9,
    ])
    let pair = image + image
    for split in 0...pair.count {
      var reader = FrameReader(jpeg: true)
      var images: [Data] = []
      try reader.append(pair.prefix(split)) { images.append($0.bytes) }
      try reader.append(pair.dropFirst(split)) { images.append($0.bytes) }
      precondition(images == [image, image], "Truncated JPEG at split \(split)")
    }
    for invalid in [Data([0, 0, 0, 0]), Data([0xff, 0xff, 0xff, 0xff]), record(3, Data([1]))] {
      var reader = FrameReader(jpeg: false)
      do {
        try reader.append(invalid) { _ in preconditionFailure("accepted invalid unit") }
        preconditionFailure("accepted invalid record")
      } catch VideoFailure.malformed {}
    }
  }

  private static func checkLoss(_ pair: Data) throws {
    var reader = FrameReader(jpeg: false)
    var units: [AccessUnit] = []
    for byte in pair + pair + pair {
      try reader.append(Data([byte])) { units.append($0) }
    }
    precondition(units.map(\.key) == [true, false, true, false, true, false])
    let decoder = FrameDecoder()
    let decoded = OSAllocatedUnfairLock(initialState: [UInt64]())
    // Lose the second keyframe. Only its dependent frame must be skipped.
    for unit in units where unit.sequence != 3 {
      try decoder.decode(unit) { _ in decoded.withLock { $0.append(unit.sequence) } }
    }
    precondition(decoded.withLock { $0 } == [1, 2, 5, 6])
  }

  // Hold the consumer until the producer has finished. Only the final picture may survive.
  private static func checkBackpressure(_ server: Server, _ landscape: Data, _ portrait: Data) {
    let stream = VideoStream(VideoSource(server.url, format: "avcc")!)
    server.begin(type: "application/octet-stream")
    for _ in 0..<12 { server.send(landscape) }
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

  static func main() throws {
    _ = NSApplication.shared
    NSApp.finishLaunching()
    weak var screen: VideoSurface?
    try autoreleasepool {
      try checkFraming()
      let landscape = avcc(320, 192)
      let portrait = avcc(192, 320)
      try checkLoss(landscape)
      let server = try Server()
      defer { server.stop() }
      let window = PlaybackWindow(
        contentRect: NSRect(x: 50, y: 50, width: 480, height: 320),
        styleMask: [.borderless], backing: .buffered, defer: false)
      window.isReleasedWhenClosed = false
      defer { window.close() }
      var sizes: [CGSize] = []
      var stalls: [String] = []
      let events = ExactNativeEvents(
        emit: { _, text in
          let event = try! JSONSerialization.jsonObject(with: Data(text.utf8)) as! [String: Any]
          let payload = (event["args"] as! [Any]).first!
          switch event["exact:event"] as! String {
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
      let mime = "multipart/x-mixed-replace; boundary=frame"
      server.begin(type: mime)
      let preview = jpeg(240, 160)
      let first = multipart(preview)
      server.send(first.prefix(49))
      server.send(first.dropFirst(49) + first)
      until { !sizes.isEmpty }
      precondition(sizes == [CGSize(width: 240, height: 160)])
      let layer = screen!.layer!.sublayers!.first as! AVSampleBufferDisplayLayer
      if #available(macOS 14.4, *) { until { layer.isReadyForDisplay } }
      props["rotation"] = "90"
      try player!.setProps(props)
      precondition(layer.bounds.size == CGSize(width: 320, height: 480))
      precondition(abs(layer.affineTransform().b - 1) < 0.001)
      let second = multipart(jpeg(160, 240))
      server.send(second + second)
      until { sizes.last == CGSize(width: 160, height: 240) }
      server.clients.last?.cancel()
      until { stalls.count == 1 }
      server.begin(type: mime)
      server.send(first + first)
      until { sizes.count == 3 }
      screen!.isHidden = true
      precondition(screen!.videoSize == .zero)
      server.expectDisconnect()
      screen!.isHidden = false
      server.begin(type: mime)
      server.send(first + first)
      until { sizes.count == 4 }
      window.visibleToViewer = false
      precondition(screen!.videoSize == .zero)
      server.expectDisconnect()
      props["format"] = "avcc"
      try player!.setProps(props)
      window.visibleToViewer = true
      server.begin(type: "application/octet-stream")
      server.send(landscape.prefix(2))
      server.send(landscape.dropFirst(2))
      until { sizes.last == CGSize(width: 320, height: 192) }
      server.send(record(4, preview))
      until { sizes.last == CGSize(width: 240, height: 160) }
      server.send(portrait)
      until { sizes.last == CGSize(width: 192, height: 320) }
      until { stalls.count == 2 }
      precondition(stalls.last == "No video for three seconds")
      props["paused"] = "true"
      try player!.setProps(props)
      props["paused"] = "false"
      try player!.setProps(props)
      server.begin(type: "application/octet-stream")
      server.clients.last!.send(
        content: nil, contentContext: .finalMessage, isComplete: true, completion: .idempotent)
      until { stalls.count == 3 }
      precondition(stalls.last == "Stream interrupted")
      server.begin(type: "application/octet-stream")
      server.send(landscape)
      until { sizes.last == CGSize(width: 320, height: 192) }
      props["paused"] = "true"
      try player!.setProps(props)
      precondition(screen!.videoSize == .zero)
      server.expectDisconnect()
      props["paused"] = "false"
      try player!.setProps(props)
      server.begin(type: "application/octet-stream")
      server.send(landscape)
      until { screen!.videoSize == CGSize(width: 320, height: 192) }
      player?.destroy()
      server.expectDisconnect()
      checkBackpressure(server, landscape, portrait)
      player = nil
      window.contentView = nil
      context.close()
    }
    until { screen == nil }
  }
}
