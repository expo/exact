import CoreGraphics
import Foundation
import ImageIO

func loadPhoto(width: Int, height: Int, orientation: Int) -> Data {
  let context = CGContext(
    data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
    space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)!
  let data = NSMutableData()
  let target = CGImageDestinationCreateWithData(data, "public.jpeg" as CFString, 1, nil)!
  CGImageDestinationAddImage(
    target, context.makeImage()!, [kCGImagePropertyOrientation: orientation] as CFDictionary)
  precondition(CGImageDestinationFinalize(target))
  return data as Data
}
