// The view and its loader share one association, even when the plan only uses symbols.
func deliveryOwner(_ owner: AnyObject) -> AnyObject {
  guard let view = owner as? SessionView else { return owner }
  return MainActor.assumeIsolated { view.imageLoader }
}

func releasePictureReader(_ loader: ImageLoader, _ source: String) -> (
  () throws -> (Data, CGFloat)?
)? {
  var path = source[...]
  while path.hasPrefix("./") { path.removeFirst(2) }
  let name = String(path)
  guard name.hasPrefix("assets/"), let host = DeliveryHost.attached(to: loader) else { return nil }
  return {
    if name.suffix(4).lowercased() == ".svg" {
      for (suffix, scale) in [(".3x.png", 3), (".png", 1)] {
        if let bytes = try host.picture("ExactImages/\(name)\(suffix)") {
          return (bytes, CGFloat(scale))
        }
      }
    }
    return try host.picture(name).map { ($0, 1) }
  }
}
