import LinkPresentation
import UIKit

extension SessionView {
  func placement(_ id: UInt32) -> (UIView, CGRect)? {
    snapshot?.node(id).map { (boxParent ?? self, $0.frame.offsetBy(dx: 8, dy: 8)) }
  }
}

@MainActor func outerShadowLayers(_ host: SessionView, _ id: UInt32) -> [CALayer] {
  host.shadows[id] ?? []
}

extension DialogPopoverAnchorMain {
  static func checkClipboardPicture(in host: SessionView, chart: UIView, parent: UIView) {
    let scroll = UIScrollView(frame: CGRect(x: 0, y: 0, width: 100, height: 32))
    parent.addSubview(scroll)
    chart.frame.origin = .zero
    scroll.addSubview(chart)
    scroll.contentSize = chart.bounds.size
    let png = host.clipboardPNG(78).flatMap { UIImage(data: $0) }
    let scale = chart.traitCollection.displayScale
    check(png?.size == CGSize(width: 150 * scale, height: 64 * scale), "copy the entire chart")
    scroll.isHidden = true
    check(host.clipboardPNG(78) == nil, "refuse a hidden chart")
    chart.removeFromSuperview()
    check(host.clipboardPNG(78) == nil, "refuse a detached chart")
  }

  static func checkFiles(in host: SessionView) throws {
    let csv = Data("word,count\r\ncafé,3\r\n海,1\r\n".utf8)
    let folder = URL(fileURLWithPath: NSHomeDirectory())
      .appendingPathComponent("Library/Application Support/data")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let original = folder.appendingPathComponent("words.csv")
    try csv.write(to: original)
    defer { try? FileManager.default.removeItem(at: original) }
    func path(_ name: String) -> [(UInt32, UInt32)] {
      [(132, 0)] + name.unicodeScalars.map { (133, $0.value) }
    }
    let words = [(UInt32(53), UInt32(0))] + path("app:/data/words.csv")
    let denied = request(words + path("app:/cache/words.csv"))
    check(denied.activity(in: host) == nil, "a denied file cancels the whole share")
    let share = request(words + path("app:/data/words.csv"))
    let sheet = share.activity(in: host)!.1
    check(sheet.completionWithItemsHandler != nil, "a plain share must release its files")
    let sources = sheet.value(forKey: "activityItems") as! [UIActivityItemSource]
    let providers = sources.compactMap {
      $0.activityViewController(sheet, itemForActivityType: nil) as? NSItemProvider
    }
    let type = "public.comma-separated-values-text"
    check(
      providers.count == 2 && providers.allSatisfy { $0.suggestedName == "words.csv" },
      "CSV filename")
    check(providers[0].registeredTypeIdentifiers.contains(type), "CSV type")
    let single = share.excerpt.configuration([providers[0]], "")
    let metadata = single.metadataProvider?(.linkPresentationMetadata) as? LPLinkMetadata
    check(metadata?.title == "words.csv", "show the filename for an untitled file")
    try Data("changed".utf8).write(to: original, options: .atomic)
    func read(_ provider: NSItemProvider) -> Data {
      var received: Data?
      provider.loadFileRepresentation(forTypeIdentifier: type) { file, _ in
        let bytes = file.flatMap { url in
          precondition(url.lastPathComponent == "words.csv")
          return try? Data(contentsOf: url)
        }
        DispatchQueue.main.async { received = bytes ?? Data() }
      }
      let deadline = Date().addingTimeInterval(10)
      while received == nil && Date() < deadline {
        RunLoop.main.run(mode: .default, before: deadline)
      }
      return received!
    }
    check(providers.allSatisfy { read($0) == csv }, "the receiver gets both original CSVs")
    sheet.completionWithItemsHandler?(nil, true, nil, nil)
    var finished = false
    DispatchQueue.main.async { finished = true }
    let deadline = Date().addingTimeInterval(10)
    while !finished && Date() < deadline {
      RunLoop.main.run(mode: .default, before: deadline)
    }
    check(providers.allSatisfy { read($0).isEmpty }, "release both copies on completion")
  }

  /// Reads both versions of a shared excerpt back from the items of its sheet.
  static func checkExcerpt(in host: SessionView) {
    var decoder = AppleShareDecoder()
    let words = [(12, "日本"), (83, "<b>日本</b>"), (13, "https://example.org/")]
    _ = decoder.read(53, 0)
    for (kind, text) in words {
      for scalar in text.unicodeScalars { _ = decoder.read(UInt32(kind), scalar.value) }
    }
    let quote = decoder.read(15, 1)!
    check(quote.activity(in: host) != nil, "present an excerpt")
    let link = URL(string: "https://example.org/")!
    check(quote.excerpt.sheet([link], "Article") == nil, "a link alone keeps its preview")
    let shared = quote.excerpt.configuration(quote.initialItems()!, "Article")
    let providers = shared.itemProvidersForActivityItemsConfiguration
    check(
      providers.count == 2 && shared.metadataProvider?(.title) as? String == "Article",
      "one excerpt, its link and their title")
    for (type, text) in [
      ("public.html", "<meta charset=\"utf-8\"><b>日本</b>"), ("public.utf8-plain-text", "日本"),
    ] {
      var version: String?
      providers[0].loadDataRepresentation(forTypeIdentifier: type) { data, _ in
        let read = data.flatMap { String(data: $0, encoding: .utf8) } ?? "unreadable"
        DispatchQueue.main.async { version = read }
      }
      let deadline = Date().addingTimeInterval(10)
      while version == nil && Date() < deadline {
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
      check(version == text, "\(type) read \(version ?? "nothing")")
    }
  }

  static func request(_ words: [(UInt32, UInt32)]) -> AppleShareDecoder.Request {
    var decoder = AppleShareDecoder()
    for (kind, argument) in words { _ = decoder.read(kind, argument) }
    return decoder.read(15, 1)!
  }

  static func loadPreview(_ metadata: LPLinkMetadata?) -> UIImage? {
    var image: UIImage?
    var done = false
    _ = metadata?.imageProvider?.loadObject(ofClass: UIImage.self) { read, _ in
      let read = read as? UIImage
      DispatchQueue.main.async { (image, done) = (read, true) }
    }
    let deadline = Date().addingTimeInterval(10)
    while metadata?.imageProvider != nil && !done && Date() < deadline {
      RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
    }
    return image
  }

  /// The sheet shows the chart, and a receiver gets the report alone.
  static func checkPreview(in host: SessionView, report: UIView) {
    let chart = UIView(frame: CGRect(x: 300, y: 20, width: 48, height: 48))
    chart.backgroundColor = .blue
    host.addSubview(report)
    host.addSubview(chart)
    host.views[78] = report
    host.views[80] = chart
    defer {
      host.views[80] = nil
      chart.removeFromSuperview()
      report.removeFromSuperview()
    }
    func shown(_ metadata: LPLinkMetadata?) -> CGSize? {
      loadPreview(metadata).map {
        CGSize(width: $0.size.width * $0.scale, height: $0.size.height * $0.scale)
      }
    }
    let scale = host.traitCollection.displayScale
    for (preview, square) in [([(UInt32(105), UInt32(80))], true), ([], false)] {
      let sheet = request([(53, 0), (11, 0x57), (14, 78)] + preview).activity(in: host)!.1
      let items = sheet.value(forKey: "activityItems") as! [UIActivityItemSource]
      check(items.count == 1, "the preview became an attachment")
      let sent = items[0].activityViewController(sheet, itemForActivityType: .saveToCameraRoll)
      check((sent as? UIImage)?.size == report.bounds.size, "a receiver gets the report")
      let metadata = items[0].activityViewControllerLinkMetadata?(sheet)
      let size = shown(metadata)!
      check(metadata?.title == "W" && (size.width == size.height) == square, "sheet shows \(size)")
    }
    let rich = request([(53, 0), (12, 0x57), (83, 0x57), (105, 80)])
    let configuration = rich.excerpt.configuration(
      rich.initialItems()!, "Week", renderSharePicture(chart))
    let metadata = configuration.metadataProvider?(.linkPresentationMetadata) as? LPLinkMetadata
    check(
      configuration.itemProvidersForActivityItemsConfiguration.count == 1
        && shown(metadata) == CGSize(width: 48 * scale, height: 48 * scale),
      "an excerpt keeps its preview")
    chart.isHidden = true
    check(
      request([(53, 0), (14, 78), (105, 80)]).activity(in: host) == nil,
      "a hidden preview refuses the entire request")
  }

  /// A box without a view, 10 points from the corner of a page. Its children stand in the page.
  static func checkBox(in host: SessionView, on route: UIView) {
    let page = UIView(frame: CGRect(x: 20, y: 30, width: 300, height: 200))
    let port = UIScrollView(frame: CGRect(x: 400, y: 100, width: 320, height: 240))
    port.contentSize = CGSize(width: 320, height: 1000)
    port.addSubview(page)
    route.addSubview(port)
    host.boxParent = page
    func box(_ id: UInt32, _ frame: CGRect, _ color: UIColor?) -> UIView {
      let view = UIView(frame: frame.offsetBy(dx: 8, dy: 8))
      view.backgroundColor = color
      page.addSubview(view)
      host.views[id] = view
      return view
    }
    func paint(_ frame: CGRect, _ color: UIColor) -> CALayer {
      let layer = CALayer()
      layer.frame = frame.offsetBy(dx: 8, dy: 8)
      layer.backgroundColor = color.cgColor
      return layer
    }
    _ = box(190, CGRect(x: 0, y: 0, width: 200, height: 100), .yellow)
    let front = box(191, CGRect(x: 10, y: 10, width: 20, height: 20), .blue)
    front.layer.zPosition = 2
    let back = box(192, CGRect(x: 20, y: 10, width: 20, height: 20), .red)
    back.layer.zPosition = 1
    let half = box(193, CGRect(x: 50, y: 10, width: 20, height: 20), .red)
    half.alpha = 0.5
    let overflow = CALayer()
    overflow.frame = CGRect(x: 15, y: 5, width: 10, height: 10)
    overflow.backgroundColor = UIColor.green.cgColor
    half.layer.addSublayer(overflow)
    host.layers[193] = overflow
    // The border of this child is a layer below its view.
    let framed = box(194, CGRect(x: 80, y: 10, width: 20, height: 20), nil)
    let border = paint(CGRect(x: 80, y: 10, width: 20, height: 20), .green)
    page.layer.insertSublayer(border, below: framed.layer)
    border.opacity = 0.5
    host.layers[194] = border
    let shadow = paint(CGRect(x: 75, y: 5, width: 30, height: 30), .blue)
    page.layer.insertSublayer(shadow, below: border)
    shadow.opacity = 0.5
    host.shadows[194] = [shadow]
    // This child paints a layer and has no view, so its own child stands in the page too.
    let ground = paint(CGRect(x: 110, y: 10, width: 30, height: 30), .green)
    page.layer.addSublayer(ground)
    host.layers[195] = ground
    _ = box(196, CGRect(x: 120, y: 10, width: 20, height: 20), .red)
    let picture = UIImageView(frame: CGRect(x: 158, y: 18, width: 20, height: 20))
    page.addSubview(picture)
    host.views[197] = picture
    host.snapshot?.childIDs = [200: [191, 192, 193, 194, 195, 197], 195: [196]]
    host.snapshot?.sizes[200] = (180, 40)
    defer {
      port.removeFromSuperview()
      for id: UInt32 in 190...197 { host.views[id] = nil }
      (host.boxParent, host.layers, host.shadows) = (nil, [:], [:])
    }

    let share = request([(53, 0), (11, 0x57), (14, 200), (105, 200)])
    check(share.activity(in: host) == nil, "a picture that is still loading refuses the box")
    picture.image = UIGraphicsImageRenderer(size: CGSize(width: 20, height: 20)).image {
      UIColor.green.setFill()
      $0.fill(CGRect(x: 0, y: 0, width: 20, height: 20))
    }
    guard let sheet = share.activity(in: host)?.1,
      let item = (sheet.value(forKey: "activityItems") as? [UIActivityItemSource])?.first,
      let sent = item.activityViewController(sheet, itemForActivityType: nil) as? UIImage,
      let preview = loadPreview(item.activityViewControllerLinkMetadata?(sheet))
    else { fatalError("share a box without a view") }
    check(sent.size == CGSize(width: 180, height: 40), "keep the padding of the box")
    for (name, image) in [("attachment", sent), ("preview", preview)] {
      let pixels = CGContext(
        data: nil, width: 180, height: 40, bitsPerComponent: 8, bytesPerRow: 180 * 4,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
      pixels.draw(image.cgImage!, in: CGRect(x: 0, y: 0, width: 180, height: 40))
      let bytes = pixels.data!.assumingMemoryBound(to: UInt8.self)
      for (x, y, color, what) in [
        (4, 20, [0, 0, 0, 0], "the sibling under the box is left out"),
        (15, 20, [0, 0, 255, 255], "the front child"),
        (25, 20, [0, 0, 255, 255], "the higher z-index is on top"),
        (35, 20, [255, 0, 0, 255], "the back child"),
        (60, 20, [128, 0, 0, 128], "half opacity"),
        (67, 20, [0, 128, 0, 128], "grouped paint"),
        (72, 20, [0, 128, 0, 128], "overflow"),
        (90, 20, [0, 128, 64, 192], "the paint below a child's view"),
        (77, 20, [0, 0, 128, 128], "the shadow of a child"),
        (115, 20, [0, 255, 0, 255], "a child that only paints"),
        (130, 20, [255, 0, 0, 255], "the child of one that only paints"),
        (160, 20, [0, 255, 0, 255], "a loaded picture"),
      ] {
        let seen = (0..<4).map { Int(bytes[(y * 180 + x) * 4 + $0]) }
        check(
          zip(seen, color).allSatisfy { abs($0 - $1) < 12 }, "\(name): \(what), got \(seen)")
      }
    }

    let place = CGRect(x: 8, y: 8, width: 180, height: 40)
    // An iPhone keeps the rectangle of a share sheet and drops its view.
    let point = sheet.popoverPresentationController!
    check(point.sourceRect == place, "the popover points at the box, not at \(point.sourceRect)")
    let plain = UIViewController()
    plain.modalPresentationStyle = .popover
    let popover = plain.popoverPresentationController!
    share.anchor(popover, in: host, source: page, box: place, button: nil)
    check(popover.sourceView === page && popover.sourceRect == place, "the box is in the page")
    port.contentOffset.y = 100
    let away = share.activity(in: host)!.1.popoverPresentationController!
    check(
      away.sourceRect.size == CGSize(width: 1, height: 1) && away.permittedArrowDirections.isEmpty,
      "a box that is scrolled away is no source")
    port.contentOffset.y = 0
    port.alpha = 0
    check(share.activity(in: host) == nil, "an invisible ancestor refuses the box")
  }
}
