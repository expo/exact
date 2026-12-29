import ExactModules
import Vision

extension ExactVisionModule {
  func detectBarcodes(context call: CallContext, args: ExactVision_DetectBarcodesArgs) async throws
    -> DetectedBarcodes
  {
    try await scan(args.image, call) { picture in
      let names: [VNBarcodeSymbology: String] = [
        .aztec: "aztec", .codabar: "codabar", .code39: "code_39", .code93: "code_93",
        .code128: "code_128", .dataMatrix: "data_matrix", .ean8: "ean_8", .ean13: "ean_13",
        .i2of5: "itf", .itf14: "itf", .pdf417: "pdf417", .qr: "qr_code", .upce: "upc_e",
      ]
      let formats = Set(args.formats ?? [])
      guard formats.isSubset(of: names.values) else {
        throw ModuleCallError.custom(
          code: "NotSupportedError", message: "Choose supported barcode formats.")
      }
      let request = VNDetectBarcodesRequest()
      #if targetEnvironment(simulator)
        // Revisions 3 and 4 miss both QR and EAN-13 on the iOS 26.5 simulator.
        request.revision = VNDetectBarcodesRequestRevision2
      #endif
      request.symbologies = names.compactMap { formats.isEmpty || formats.contains($1) ? $0 : nil }
      try picture.perform(request)
      let observations = request.results ?? []
      #if targetEnvironment(simulator)
        // Revision 2 reports individual scan lines as well as the whole label.
        // Keep the largest box and allow for scan lines just beyond its edges.
        func area(_ item: VNBarcodeObservation) -> CGFloat {
          item.boundingBox.width * item.boundingBox.height
        }
        var labels: [VNBarcodeObservation] = []
        for item in observations.sorted(by: { area($0) > area($1) }) {
          let center = CGPoint(x: item.boundingBox.midX, y: item.boundingBox.midY)
          let duplicate = labels.contains { label in
            let box = label.boundingBox
            return label.symbology == item.symbology
              && label.payloadStringValue == item.payloadStringValue
              && box.insetBy(dx: -0.1 * box.width, dy: -0.1 * box.height).contains(center)
          }
          if !duplicate { labels.append(item) }
        }
      #else
        let labels = observations
      #endif
      let codes = labels.compactMap { observation -> DetectedBarcode? in
        guard let value = observation.payloadStringValue, let format = names[observation.symbology]
        else { return nil }
        return DetectedBarcode(
          rawValue: value, format: format, boundingBox: picture.box(observation.boundingBox))
      }
      return DetectedBarcodes(barcodes: codes, width: picture.width, height: picture.height)
    }
  }
}
