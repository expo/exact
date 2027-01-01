func attachPictureLoader(_ host: DeliveryHost?, to owner: AnyObject) {
  guard let view = owner as? SessionView else { return }
  MainActor.assumeIsolated { DeliveryHost.attach(host, to: view.imageLoader) }
}

func releasePictureReader(_ loader: ImageLoader, _ name: String) -> (() throws -> (Data, CGFloat)?)?
{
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
