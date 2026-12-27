import UIKit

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
}
