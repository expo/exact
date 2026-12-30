let macCoreOffMain = false

enum SceneNativeEvent: UInt32 { case load, imageerror }
enum SceneTable { case imagesource }

final class Snapshot {
  let header = ExactSceneHeader()
  var values: [String] = []
  var path = "café"
  var image = ExactSceneImageSource()
  var mounted = ExactSceneNode()

  func node(_ id: UInt32) -> ExactSceneNode? { mounted }
  func row(_ id: UInt32, _ table: SceneTable) -> ExactSceneImageSource? { image }
  func sideText(_ id: UInt32, _ table: SceneTable) -> String { path }
}

@MainActor final class SessionView: NSView {
  let retired = false
  let snapshot: Snapshot? = Snapshot()
  var session: UnsafeMutableRawPointer? { Unmanaged.passUnretained(self).toOpaque() }
  var views: [UInt32: NSView] = [1: NSView()]
  var deliveries = 0
  func take() { deliveries += 1 }
}

func postAppNativeEvent(
  _ session: UnsafeMutableRawPointer, _ target: ExactSceneTarget, _ kind: UInt32,
  _ value: String, _ scene: Snapshot
) -> Bool {
  scene.values.append(value)
  return true
}

MainActor.assumeIsolated {
  let host = SessionView()
  let scene = host.snapshot!
  @MainActor func complete(_ event: SceneNativeEvent = .load) {
    MacImageResults.notify(
      host, id: 1, generation: scene.mounted.generation, kind: scene.image.kind,
      source: scene.path, view: host.views[1], result: ImageLoadResult(event, nil))
  }
  @MainActor func drain() {
    var drained = false
    DispatchQueue.main.async { drained = true }
    let deadline = Date().addingTimeInterval(2)
    while !drained && Date() < deadline {
      _ = RunLoop.main.run(mode: .default, before: deadline)
    }
    precondition(drained)
  }
  MacImageResults.begin(host)
  complete()
  drain()
  precondition(host.deliveries == 0)
  MacImageResults.finish(host, false)
  complete()
  drain()
  precondition(host.deliveries == 0 && !MacImageResults.pending(host), "refused image delivered")
  MacImageResults.begin(host)
  complete()
  MacImageResults.finish(host, true)
  scene.path = "cafe\u{301}"
  drain()
  precondition(host.deliveries == 0, "source bytes changed")
  complete()
  drain()
  precondition(host.deliveries == 1)
  complete()
  drain()
  precondition(host.deliveries == 1, "duplicate delivery")
  scene.image.kind = 3
  for event in [SceneNativeEvent.load, .imageerror, .imageerror, .load] {
    complete(event)
    drain()
  }
  precondition(host.deliveries == 4, "lost a cache result transition or repeated a miss")
}

MainActor.assumeIsolated {
  let host = SessionView()
  let scene = host.snapshot!
  let loader = MacImageLoader()
  let view = SceneImageView(nodeId: 1, frame: NSMakeRect(0, 0, 100, 100))
  host.views[1] = view
  scene.image.kind = 1
  for data in [
    loadPhoto(width: 4032, height: 3024, orientation: 6),
    loadPhoto(width: 40, height: 20, orientation: 1),
  ] {
    let source = "data:image/jpeg;base64," + data.base64EncodedString()
    scene.path = source
    let before = scene.values.count
    view.configure(
      source: source, kind: 1, fit: 2, tint: nil, label: "Photo", scale: 1, loader: loader
    ) { size in
      precondition(size != nil)
      MacImageResults.notify(
        host, id: 1, generation: scene.mounted.generation, kind: 1, source: source, view: view,
        result: ImageLoadResult(.load, size))
    }
    let until = Date().addingTimeInterval(10)
    while scene.values.count == before && Date() < until {
      _ = RunLoop.main.run(mode: .default, before: until)
    }
    precondition(view.currentImage!.height <= 100)
  }
  precondition(scene.values == ["3024.0,4032.0", "40.0,20.0"], "load sizes \(scene.values)")
}

extension MacImageLoader {
  static func checkSVGLoadSizes() throws {
    for (attributes, expected) in [
      ("", CGSize(width: 300, height: 150)),
      ("width='100%' height='100%'", CGSize(width: 300, height: 150)),
      ("viewBox='0 0 24 16'", CGSize(width: 24, height: 16)),
      ("width='16' height='8'", CGSize(width: 16, height: 8)),
    ] {
      let svg =
        "<svg xmlns='http://www.w3.org/2000/svg' \(attributes)><rect width='9' height='9'/></svg>"
      let loaded = try decodeRemote(Data(svg.utf8), pixels: CGSize(width: 100, height: 100), fit: 2)
      precondition(loaded.natural == expected, "SVG size \(loaded.natural) for \(attributes)")
    }
  }
}
try MacImageLoader.checkSVGLoadSizes()
