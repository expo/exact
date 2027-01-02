// Shadow the picker in this executable only. No service receives the items.
final class NSSharingServicePicker: AppKit.NSSharingServicePicker {
  let items: [Any]
  weak var source: NSView?
  var rect = NSRect.zero

  override init(items: [Any]) {
    precondition(items.first as? String != "Partial")
    self.items = items
    super.init(items: items)
  }

  override func show(relativeTo rect: NSRect, of view: NSView, preferredEdge: NSRectEdge) {
    precondition(source == nil)
    source = view
    self.rect = rect
  }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("wrong session owner")
    }
    let named = AppleShareDecoder.Request(title: "../月:計/\\?🧑🏽‍🎓.PNG")
    precondition(named.png(Data(), index: 0).suggestedName == "月計🧑🏽‍🎓.png")
    precondition(named.png(Data(), index: 1).suggestedName == "月計🧑🏽‍🎓 2.png")
    let empty = AppleShareDecoder.Request(title: "../...")
    precondition(empty.png(Data(), index: 0).suggestedName == "Image.png")
    let prefix = String(repeating: "a", count: 209)
    let long = AppleShareDecoder.Request(title: prefix + "🧑🏽‍🎓")
    precondition(long.png(Data(), index: 0).suggestedName == prefix + ".png")
    let bidi = AppleShareDecoder.Request(title: "a\u{2066}b")
    precondition(bidi.png(Data(), index: 0).suggestedName == "ab.png")
    window.colorSpace = .sRGB
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while true {
        window.layoutIfNeeded()
        if ready() { return }
        if Date() > deadline { fatalError("waiting for \(label)") }
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    until("picture") {
      guard let node = find("hero"), let view = host.views[node] as? SceneImageView else {
        return false
      }
      return view.currentImage != nil && view.window === window
    }
    func press(_ name: String, from source: NSView? = nil, rect: NSRect? = nil)
      -> NSSharingServicePicker
    {
      let node = find(name)!
      precondition(host.performAccessiblePress(node))
      until(name) { host.sharing.picker != nil }
      let picker = host.sharing.picker!
      let view = source ?? host.views[node]!
      let expected = rect ?? view.bounds
      guard picker.source === view, view.window === window, !expected.isEmpty,
        picker.rect == expected
      else {
        fatalError(
          "Share \(name) expected \(view) \(expected), got \(String(describing: picker.source)) \(picker.rect)"
        )
      }
      host.sharing.sharingServicePicker(picker, didChoose: nil)
      return picker
    }
    let size = window.contentView!.bounds.size
    let appearance = window.appearance
    window.appearance = NSAppearance(named: .darkAqua)
    window.setContentSize(NSSize(width: 240, height: size.height))
    until("narrow window") { host.bounds.width == 240 }
    func checkReportTree() {
      var names = [String]()
      func visit(_ elements: [Any]) {
        for case let element as NSAccessibilityProtocol in elements {
          names += [
            element.accessibilityLabel(), element.accessibilityTitle(),
            element.accessibilityValue() as? String,
          ].compactMap { $0 }
          visit(element.accessibilityChildren() ?? [])
        }
      }
      visit(host.accessibilityChildren() ?? [])
      precondition(names.contains("Share report"), "\(names)")
      precondition(!names.contains("Last row") && !names.contains { $0.contains("completed") })
      precondition(host.views[find("total")!]!.window == nil)
      let actions = host.views[find("actions")!] as! NSScrollView
      let document = actions.documentView!.frame.size
      precondition(document.width <= 180 && document.height == 320, "\(document)")
    }
    checkReportTree()
    window.colorSpace = .displayP3
    let report = press("reportButton").items
    precondition(report.count == 1)
    let titled = report[0] as! NSPreviewRepresentingActivityItem
    precondition(titled.imageProvider?.canLoadObject(ofClass: NSImage.self) == true)
    let picture = sharedPNG(titled, "Today")
    let rep = picture.representations.first as! NSBitmapImageRep
    let png = NSBitmapImageRep(data: rep.representation(using: .png, properties: [:])!)!
    precondition(png.pixelsWide == 720 && png.pixelsHigh == 2060)
    let background = png.colorAt(x: 710, y: 20)!
    precondition(background.alphaComponent == 1 && background.redComponent < 0.05)
    let middle = png.colorAt(x: 710, y: 200)!
    let lastRow = png.colorAt(x: 710, y: 2050)!
    precondition(middle.blueComponent > 0.95 && middle.redComponent < 0.05)
    precondition(lastRow.redComponent > 0.95 && lastRow.blueComponent < 0.05)
    precondition(
      (0..<60).contains { y in
        (0..<720).contains { x in png.colorAt(x: x, y: y)!.redComponent > 0.9 }
      })
    precondition(host.snapshot!.text(find("total")!) == "12 completed")
    checkReportTree()
    func samples(_ name: String) -> [NSBitmapImageRep] {
      press(name).items.map { ($0 as! NSImage).representations.first as! NSBitmapImageRep }
    }
    let artwork = host.views.values.compactMap { $0 as? SceneImageView }.filter {
      $0.window == nil && $0.frame.size == CGSize(width: 40, height: 20)
    }
    precondition(artwork.count == 2)
    until("report images") { artwork.allSatisfy { $0.currentImage != nil } }
    let darkSamples = samples("samples")
    window.appearance = NSAppearance(named: .aqua)
    let lightSamples = samples("samples")
    let fresh = samples("fresh")[0]
    precondition(lightSamples[2].tiffRepresentation! == fresh.tiffRepresentation!)
    for scale in 1...3 {
      let dark = darkSamples[scale - 1]
      let light = lightSamples[scale - 1]
      precondition(
        dark.pixelsWide == 60 * scale && dark.pixelsHigh == (scale == 3 ? 76 : 54) * scale)
      precondition(dark.colorSpace == .sRGB)
      func ink(_ x: Int, _ y: Int) -> CGFloat {
        dark.colorAt(x: x, y: y)!.redComponent
      }
      // A quarter-point border covers exactly one pixel at each scale.
      precondition(ink(0, 5 * scale) > 0.98 && ink(1, 5 * scale) < 0.02)
      // The left edge of the H should reach solid ink within one antialiased pixel.
      let edge = (0..<6 * scale).map { ink($0, 18 * scale) }
      let first = edge.firstIndex { $0 > 0.02 }!
      precondition(first > 0 && edge[first + 1] > 0.95, "\(scale)× H edge \(edge)")
      precondition(ink(10 * scale, 44 * scale) > 0.95)
      precondition(light.colorAt(x: 10 * scale, y: 44 * scale)!.redComponent < 0.05)
    }
    let icons = host.views.values.compactMap { $0 as? SceneVectorView }
    precondition(icons.count == 2)
    func checkSpace(_ view: NSView) {
      let image = view.layer!.contents as! CGImage
      precondition(image.colorSpace?.name == CGColorSpace.sRGB)
    }
    checkSpace(host.views[find("total")!]!)
    icons.forEach(checkSpace)
    for (sample, dark) in [(darkSamples[2], true), (lightSamples[2], false)] {
      let circle = sample.colorAt(x: 30, y: 192)!
      precondition(circle.alphaComponent == 1 && circle.greenComponent < 0.05)
      precondition(dark ? circle.redComponent > 0.95 : circle.blueComponent > 0.95)
      let photo = sample.colorAt(x: 120, y: 192)!
      precondition(
        photo.alphaComponent == 1 && photo.redComponent > 0.95 && photo.blueComponent < 0.05)
      // At 3× the 0.2-point inset leaves one pixel clear, even under an offset parent.
      precondition(sample.colorAt(x: 0, y: 225)!.alphaComponent == 0)
      precondition(sample.colorAt(x: 1, y: 225)!.greenComponent > 0.45)
    }
    window.colorSpace = .sRGB
    let item = press("previewReport").items.first as! NSPreviewRepresentingActivityItem
    var reportPreview: Data?
    _ = item.imageProvider?.loadObject(ofClass: NSImage.self) { object, _ in
      let data = (object as? NSImage)?.tiffRepresentation
      DispatchQueue.main.async { reportPreview = data }
    }
    until("report preview") { reportPreview != nil }
    let previewPixels = NSBitmapImageRep(data: reportPreview!)!
    precondition(previewPixels.pixelsWide == 720 && previewPixels.pixelsHigh == 2060)
    let bottom = previewPixels.colorAt(x: 710, y: 2050)!
    precondition(bottom.redComponent > 0.95 && bottom.blueComponent < 0.05)
    window.appearance = appearance
    window.setContentSize(size)
    until("original size") { host.bounds.width == size.width }
    let first = press("send").items.map { $0 as! NSPreviewRepresentingActivityItem }
    precondition(first.count == 3 && first[0].item as? String == "Look 🏔")
    precondition((first[1].item as? URL)?.absoluteString == "https://example.org/")
    let image = sharedPNG(first[2], "山")
    let pixels = image.representations.first as! NSBitmapImageRep
    precondition(
      first.allSatisfy { $0.title == "山" } && image.size == NSSize(width: 40, height: 20))
    precondition(pixels.pixelsWide == Int(40 * window.backingScaleFactor))
    precondition(
      pixels.colorAt(x: pixels.pixelsWide / 2, y: pixels.pixelsHigh / 2)!.alphaComponent > 0)
    let second = press("resize").items
    precondition(second.count == 1 && sharedPNG(second[0], "Wide").size.width == 80)
    let chosen = press("chosen").items
    let shown = chosen.first as? NSPreviewRepresentingActivityItem
    precondition(chosen.count == 1 && shown?.title == "Report")
    let summary = sharedPNG(shown!, "Report")
    let bitmap = summary.representations.first as! NSBitmapImageRep
    let scale = window.backingScaleFactor
    precondition(summary.size.width > 150 && summary.size.height > 24)
    precondition(bitmap.pixelsWide == Int(summary.size.width * scale))
    var lines = Set<Int>()
    for y in 0..<bitmap.pixelsHigh {
      for x in 0..<bitmap.pixelsWide where bitmap.colorAt(x: x, y: y)!.alphaComponent > 0 {
        precondition(min(x, y, bitmap.pixelsWide - x, bitmap.pixelsHigh - y) >= Int(10 * scale))
        lines.insert(y < bitmap.pixelsHigh / 2 ? 0 : 1)
      }
    }
    precondition(lines.count == 2, "both labels must draw inside the padding")
    var preview: NSSize?
    _ = shown?.imageProvider?.loadObject(ofClass: NSImage.self) { image, _ in
      let size = (image as? NSImage)?.size ?? .zero
      DispatchQueue.main.async { preview = size }
    }
    until("preview") { preview != nil }
    precondition(preview == NSSize(width: 20, height: 20), "\(preview!)")
    checkCard(host, find, until) { press("card", from: $0, rect: $1).items }
    let quote = press("excerpt").items
    until("next quote") { host.snapshot!.text(find("quote")!) == "Quote 次" }
    checkExcerpt(quote, ["<meta charset=\"utf-8\"><meta name=a content=charset><b>日本</b>", "日本"])
    checkExcerpt(
      press("excerpt").items, ["<meta charset=\"utf-8\"><meta charset=UTF-8><b>次</b>", "次"])
    // No bitmap stands in for a picture that is still loading.
    for name in ["broken", "loading"] {
      let broken = host.views[find(name)!] as! SceneImageView
      broken.resetForRecycle(newId: broken.nodeId)
      guard !broken.hasPicture else { fatalError("the picture stayed") }
    }
    let csv = Data("word,count\r\ncafé,3\r\n海,1\r\n".utf8)
    let data = URL(fileURLWithPath: NSHomeDirectory())
      .appendingPathComponent("Library/Application Support")
      .appendingPathComponent(Bundle.main.bundleIdentifier!)
      .appendingPathComponent("data")
    try! FileManager.default.createDirectory(at: data, withIntermediateDirectories: true)
    let original = data.appendingPathComponent("words.csv")
    try! csv.write(to: original)
    let cache = URL(fileURLWithPath: NSHomeDirectory())
      .appendingPathComponent("Library/Caches")
      .appendingPathComponent(Bundle.main.bundleIdentifier!)
      .appendingPathComponent("cache")
    try! FileManager.default.createDirectory(at: cache, withIntermediateDirectories: true)
    try! csv.write(to: cache.appendingPathComponent("words.csv"))
    precondition(host.performAccessiblePress(find("export")!))
    until("CSV") { host.sharing.picker != nil }
    let exported = host.sharing.picker!
    guard let snapshotURL = exported.items.first as? URL,
      snapshotURL.lastPathComponent == "words.csv"
    else {
      fatalError("the granted share must offer words.csv")
    }
    try! Data("edited".utf8).write(to: original)
    precondition(try! Data(contentsOf: snapshotURL) == csv)
    exported.delegate!.sharingServicePicker?(exported, didChoose: nil)
    precondition(!FileManager.default.fileExists(atPath: snapshotURL.path))
    try! csv.write(to: data.appendingPathComponent("unseen.csv"))
    let last = press("invalid").items
    precondition(last as? [String] == ["After"])

    func result(_ expected: String) {
      until(expected) { host.snapshot!.text(find("result")!) == expected }
    }
    func ask(_ name: String = "link") {
      precondition(host.performAccessiblePress(find(name)!))
    }
    func open(_ answers: Int) -> NSSharingServicePicker {
      ask()
      result("\(answers) waiting")
      until("share link") { host.sharing.picker != nil }
      let picker = host.sharing.picker!
      precondition(picker.source === host.views[find("link")!])
      let link = picker.items.first as! NSPreviewRepresentingActivityItem
      precondition(link.title == "Review" && link.imageProvider != nil)
      precondition((link.item as? URL)?.absoluteString == "https://example.org/word")
      return picker
    }
    let dismissed = open(0)
    dismissed.delegate!.sharingServicePicker?(dismissed, didChoose: nil)
    result("1 cancelled")
    ask("bad")
    result("1 failed")

    let service = NSSharingService(title: "Copy", image: image, alternateImage: nil) {}
    try! csv.write(to: original)
    ask("pair")
    until("two files") { host.sharing.picker != nil }
    let pair = host.sharing.picker!
    let urls = pair.items.compactMap { $0 as? URL }
    precondition(pair.items.count == 3 && pair.items[1] is NSImage)
    precondition(urls.count == 2 && urls[0] != urls[1])
    pair.delegate!.sharingServicePicker?(pair, didChoose: service)
    try! Data("replaced".utf8).write(to: original, options: .atomic)
    for url in urls {
      precondition(url.lastPathComponent == "words.csv")
      precondition(try! Data(contentsOf: url) == csv)
    }
    service.delegate!.sharingService?(service, didShareItems: pair.items)
    precondition(urls.allSatisfy { !FileManager.default.fileExists(atPath: $0.path) })
    func choose(_ answers: Int) -> NSSharingServiceDelegate {
      let picker = open(answers)
      let observer = picker.delegate!
      if answers == 1 {
        service.delegate = nil
      } else {
        service.delegate = observer.sharingServicePicker?(picker, delegateFor: service) ?? nil
      }
      observer.sharingServicePicker?(picker, didChoose: service)
      precondition(service.subject == "Review")
      precondition(host.sharing.picker == nil)
      guard let delegate = service.delegate else { fatalError("chosen service has no delegate") }
      return delegate
    }
    let copy = choose(1)
    copy.sharingService?(service, didShareItems: [])
    result("2 completed")
    ask("missing")
    result("2 failed")
    let composer = choose(2)
    copy.sharingService?(service, didShareItems: [])
    composer.sharingService?(service, didFailToShareItems: [], error: CocoaError(.userCancelled))
    result("3 cancelled")
    let error = choose(3)
    error.sharingService?(service, didFailToShareItems: [], error: CocoaError(.fileWriteUnknown))
    error.sharingService?(service, didShareItems: [])
    result("3 failed")

    // A service may already have a delegate, or disappear without calling back.
    try! csv.write(to: original)
    func transfer(to receiver: NSSharingService) -> URL {
      ask("export")
      until("file transfer") { host.sharing.picker != nil }
      let picker = host.sharing.picker!
      picker.delegate!.sharingServicePicker?(picker, didChoose: receiver)
      let url = picker.items[0] as! URL
      precondition(try! Data(contentsOf: url) == csv)
      return url
    }
    for owner in [copy, nil] {
      let file = autoreleasepool {
        let silent = NSSharingService(title: "Silent", image: image, alternateImage: nil) {}
        silent.delegate = owner
        return withExtendedLifetime(silent) { transfer(to: silent) }
      }
      if FileManager.default.fileExists(atPath: file.path) { fatalError("service left a copy") }
    }

    let actions = host.views[find("actions")!] as! NSScrollView
    let send = host.views[find("send")!]!
    let hero = host.views[find("hero")!]!
    func scroll(_ y: CGFloat) {
      actions.contentView.scroll(to: NSPoint(x: 0, y: y))
      until("actions at \(y)") { actions.documentVisibleRect.minY == y }
    }
    scroll(16)
    let partial = NSRect(x: 0, y: 16, width: send.bounds.width, height: 24)
    _ = press("send", rect: partial)
    scroll(120)
    _ = press("send", from: hero)
    let content = window.contentView!
    let center = NSRect(x: content.bounds.midX, y: content.bounds.midY, width: 1, height: 1)
    _ = press("invalid", from: content, rect: center)
    scroll(0)
    _ = press("send")

    window.styleMask.insert(.fullSizeContentView)
    window.layoutIfNeeded()
    let frame = send.convert(send.bounds, to: nil)
    let exposed = frame.intersection(window.contentLayoutRect)
    precondition(!exposed.isEmpty && exposed.height < frame.height)
    _ = press("send", rect: send.convert(exposed, from: nil))
    _ = choose(3)
    let receiver = NSSharingService(title: "Compose", image: image, alternateImage: nil) {}
    let file = transfer(to: receiver)
    precondition(host.sharing.results.pending.count == 1)
    host.retireWindow()
    precondition(host.sharing.results.pending.isEmpty, "retired window kept the share delegate")
    precondition(try! Data(contentsOf: file) == csv)
    receiver.delegate!.sharingService?(
      receiver, didFailToShareItems: [file], error: CocoaError(.userCancelled))
    precondition(!FileManager.default.fileExists(atPath: file.path))
  }
}

@MainActor private func sharedPNG(_ value: Any, _ title: String) -> NSImage {
  let item = value as! NSPreviewRepresentingActivityItem
  precondition(item.title == title)
  let provider = item.item as! NSItemProvider
  precondition(provider.suggestedName == title + ".png")
  var image: NSImage?
  _ = provider.loadDataRepresentation(forTypeIdentifier: "public.png") { data, _ in
    DispatchQueue.main.async {
      let pixels = NSBitmapImageRep(data: data!)!
      image = NSImage(size: pixels.size)
      image!.addRepresentation(pixels)
    }
  }
  let deadline = Date().addingTimeInterval(10)
  while image == nil && Date() < deadline {
    RunLoop.main.run(until: Date().addingTimeInterval(0.01))
  }
  return image!
}

/// A box without a view, in a document whose rows have moved together.
@MainActor private func checkCard(
  _ host: SessionView, _ find: (String) -> UInt32?, _ until: (String, () -> Bool) -> Void,
  _ share: (NSView, NSRect) -> [Any]
) {
  func expect(_ holds: Bool, _ what: String) { if !holds { fatalError(what) } }
  let deck = host.views[find("deck")!] as! NSScrollView
  let document = host.views[find("first")!]!.superview!
  expect(host.performAccessiblePress(find("move")!), "move")
  until("moved document") { document.bounds.minY != 0 }
  expect(host.performAccessiblePress(find("deal")!), "deal")
  until("card") { host.testIds.values.contains("title") }
  let field = find("title")!
  expect(host.fieldMaterials[field]?.superview === document, "the field has a sibling backdrop")
  // The control is scrolled away, so the picker points at the card.
  let card = NSRect(x: 0, y: 26 + document.bounds.minY, width: 100, height: 20)
  // A legacy scroll bar can clip the anchor. The picture still includes the whole card.
  let anchor = card.intersection(deck.documentVisibleRect)
  expect(!anchor.isEmpty, "the card is visible")
  let item = share(document, anchor)[0] as! NSPreviewRepresentingActivityItem
  var preview: NSImage?
  _ = item.imageProvider?.loadObject(ofClass: NSImage.self) { image, _ in
    let image = image as? NSImage
    DispatchQueue.main.async { preview = image }
  }
  until("card preview") { preview != nil }
  for image in [sharedPNG(item, "Card"), preview!] {
    expect(image.size == card.size, "card size \(image.size)")
    let bitmap = NSBitmapImageRep(data: image.tiffRepresentation!)!
    let scale = CGFloat(bitmap.pixelsWide) / card.width
    func color(_ x: CGFloat, _ y: CGFloat) -> [CGFloat] {
      let color = bitmap.colorAt(x: Int(x * scale), y: Int(y * scale))!
      let alpha = color.alphaComponent
      return [color.redComponent * alpha, color.blueComponent * alpha, alpha].map {
        ($0 * 10).rounded() / 10
      }
    }
    expect(color(5, 10) == [0, 0, 0] && color(25, 2) == [0, 0, 0], "clear padding")
    expect(color(15, 10) == [0, 1, 1], "blue at its place: \(color(15, 10))")
    expect(color(11, 10) == [0, 0, 1], "black border: \(color(11, 10))")
    expect(color(25, 10) == [0, 1, 1], "the higher z-index is on top: \(color(25, 10))")
    expect(color(35, 10) == [1, 0, 1], "red at its place: \(color(35, 10))")
    expect(color(50, 17) == [0, 0, 0.5], "half shadow: \(color(50, 17))")
    expect(color(80, 10)[2] > 0, "field backdrop: \(color(80, 10))")
    expect(color(50, 10) == [0.5, 0, 0.5], "half red: \(color(50, 10))")
  }
  deck.contentView.scroll(to: NSPoint(x: 0, y: document.bounds.minY + 100))
  until("card scrolled away") { !document.visibleRect.intersects(card) }
  let content = host.window!.contentView!
  let middle = NSRect(x: content.bounds.midX, y: content.bounds.midY, width: 1, height: 1)
  _ = share(content, middle)
}

/// A receiver finds one item and asks it for each version, after the page has moved on.
@MainActor func checkExcerpt(_ items: [Any], _ expected: [String]) {
  guard items.count == 1,
    let item = (items[0] as? NSPreviewRepresentingActivityItem)?.item as? NSItemProvider
  else {
    fatalError("not one excerpt: \(items)")
  }
  let types = ["public.html", "public.utf8-plain-text"]
  precondition(item.registeredTypeIdentifiers == types, "\(item.registeredTypeIdentifiers)")
  let versions = types.map { type in
    var version: String?
    let asked = item.loadDataRepresentation(forTypeIdentifier: type) { data, _ in
      let text = data.flatMap { String(data: $0, encoding: .utf8) }
      DispatchQueue.main.async { version = text ?? "unreadable" }
    }
    let deadline = Date().addingTimeInterval(10)
    while version == nil && Date() < deadline {
      RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
    precondition(asked.isFinished)
    return version
  }
  precondition(versions == expected, "\(versions)")
}

// Intercept the file operation in this executable. An unavailable preview must stop the capture.
func fclonefileat(_ fd: Int32, _ folder: Int32, _ path: String, _ flags: UInt32) -> Int32 {
  if path.hasSuffix("/unseen.csv") { fatalError("cloned before checking the preview") }
  return Darwin.fclonefileat(fd, folder, path, flags)
}
