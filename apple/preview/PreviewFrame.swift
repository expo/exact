import UIKit

/// Scale the enclosing view so a wide example keeps its logical viewport and hit targets.
@MainActor private final class PreviewFrame: UIView {
  var display: PreviewDisplay
  var listener: AnyObject?
  init(_ display: PreviewDisplay) {
    self.display = display
    super.init(frame: .zero)
    clipsToBounds = true
    layer.borderColor = UIColor.systemGray.cgColor
  }

  required init?(coder: NSCoder) { nil }

  func fit(_ area: CGRect) -> CGRect {
    guard area.width > 0, area.height > 0 else { return bounds }
    let (size, scale) = display.fit(area.size)
    bounds = CGRect(origin: .zero, size: size)
    center = CGPoint(x: area.midX, y: area.midY)
    transform = CGAffineTransform(scaleX: scale, y: scale)
    layer.borderWidth = display.framed ? 1 / scale : 0
    return bounds
  }

  func apply(_ view: SessionView) {
    window?.overrideUserInterfaceStyle =
      display.scheme.map { $0 == "dark" ? .dark : .light } ?? .unspecified
    view.refreshBodyFonts()
    view.fitViewport(cover: view.viewportCover)
    view.scheduleViewportUpdate()
  }
}

private func previewListener(_: String, _: some UIView) throws -> AnyObject? { nil }

@MainActor func mountPreview(_ parent: UIView, _ host: SessionView) {
  let url = Bundle.main.bundleURL.appendingPathComponent("preview.json")
  do {
    let display = try JSONDecoder().decode(PreviewDisplay.self, from: Data(contentsOf: url))
    let frame = PreviewFrame(display)
    if let path = argument("--edit-socket") {
      frame.listener = try previewListener(path, host)
    }
    parent.addSubview(frame)
    frame.addSubview(host)
    frame.apply(host)
    host.font = display.font ?? host.font
  } catch {
    parent.addSubview(host)
    host.refuse("Cannot read preview settings: \(error)")
  }
}

@MainActor func previewFrame(_ view: SessionView, _ area: CGRect) -> CGRect {
  (view.superview as? PreviewFrame)?.fit(area) ?? area
}

@MainActor func previewFont(_ view: SessionView) -> Float? {
  (view.superview as? PreviewFrame)?.display.font
}

@MainActor func previewBody(_ view: SessionView) -> UIFont? {
  previewFont(view).map { UIFont.systemFont(ofSize: CGFloat($0)) }
}

@MainActor func previewPreferences(_ view: SessionView, _ bits: UInt32) -> UInt32 {
  guard let display = (view.superview as? PreviewFrame)?.display else { return bits }
  let flags = display.motion(bits)
  guard let scheme = display.scheme else { return flags }
  return scheme == "dark" ? flags | 16 : flags & ~16
}

func previewRequest(_ view: SessionView, _ data: Data) -> [String: Any]? {
  MainActor.assumeIsolated {
    guard let frame = view.superview as? PreviewFrame,
      let record = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
      let payload = record["preview"]
    else { return nil }
    if let value = payload as? [String: Any] {
      do {
        let next = try JSONDecoder().decode(
          PreviewDisplay.self, from: JSONSerialization.data(withJSONObject: value))
        guard next != frame.display else { return ["applied": true] }
        frame.display = next
        frame.apply(view)
        view.publishPendingViewport()
        return ["applied": true]
      } catch {
        return ["applied": false, "reason": error.localizedDescription]
      }
    }
    return [
      "applied": true, "width": view.bounds.width, "height": view.bounds.height,
      "scale": frame.transform.a, "reducedMotion": viewportPreferences(view) & 1 != 0,
      "dark": view.traitCollection.userInterfaceStyle == .dark, "font": view.font,
      "labels": view.views.values.compactMap { ($0 as? UILabel)?.font.pointSize }.sorted(),
    ]
  }
}
