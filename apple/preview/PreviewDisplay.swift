import Foundation

/// Only a named example links this record. Missing values follow the window.
struct PreviewDisplay: Decodable, Equatable {
  let width, height: CGFloat?
  let scheme: String?
  let textScale: CGFloat?
  let reducedMotion: Bool?

  enum CodingKeys: String, CodingKey {
    case width, height, scheme
    case textScale = "text-scale"
    case reducedMotion = "reduced-motion"
  }

  var font: Float? { textScale.map { Float(16 * $0) } }
  var framed: Bool { width != nil || height != nil }

  func fit(_ area: CGSize) -> (size: CGSize, scale: CGFloat) {
    let size = CGSize(width: width ?? area.width, height: height ?? area.height)
    return (size, min(1, area.width / size.width, area.height / size.height))
  }

  func motion(_ bits: UInt32) -> UInt32 {
    guard let reducedMotion else { return bits }
    return reducedMotion ? bits | 1 : bits & ~1
  }
}
