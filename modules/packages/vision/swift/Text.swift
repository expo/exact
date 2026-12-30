import ExactModules
import Vision

extension ExactVisionModule {
  func detectText(context call: CallContext, args: ExactVision_DetectTextArgs) async throws
    -> DetectedText
  {
    try await scan(args.image, call) { picture in
      let request = VNRecognizeTextRequest()
      request.recognitionLevel = .accurate
      request.usesLanguageCorrection = false
      try picture.perform(request)
      let lines = (request.results ?? []).compactMap { observation -> TextLine? in
        guard let text = observation.topCandidates(1).first?.string else { return nil }
        return TextLine(rawValue: text, boundingBox: picture.box(observation.boundingBox))
      }
      return DetectedText(lines: lines, width: picture.width, height: picture.height)
    }
  }
}
