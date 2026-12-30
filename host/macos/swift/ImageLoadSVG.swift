import Foundation

// AppKit can use the bounds of the painted shapes for an SVG with no viewport.
// Only the root element can declare the viewport of the image.
private final class SVGViewport: NSObject, XMLParserDelegate {
  var useDefault = false

  func parser(
    _ parser: XMLParser, didStartElement element: String, namespaceURI: String?,
    qualifiedName: String?, attributes: [String: String]
  ) {
    func absolute(_ attribute: String) -> Bool {
      guard let value = attributes[attribute]?.trimmingCharacters(in: .whitespacesAndNewlines)
      else { return false }
      return !value.isEmpty && value != "auto" && !value.hasSuffix("%")
    }
    useDefault =
      element == "svg" && attributes["viewBox"] == nil
      && !absolute("width") && !absolute("height")
    parser.abortParsing()
  }
}

func macSVGSize(_ data: Data, _ measured: CGSize) -> CGSize {
  let viewport = SVGViewport()
  let parser = XMLParser(data: data)
  parser.shouldProcessNamespaces = true
  parser.delegate = viewport
  parser.parse()
  return viewport.useDefault ? CGSize(width: 300, height: 150) : measured
}
