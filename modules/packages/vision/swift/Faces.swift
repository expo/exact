import ExactModules
import Vision

extension ExactVisionModule {
  func detectFaces(context call: CallContext, args: ExactVision_DetectFacesArgs) async throws
    -> DetectedFaces
  {
    let limit = args.maxDetectedFaces.map(Int.init)
    if let limit, limit < 1 {
      throw ModuleCallError.invalidArgument(
        field: "maxDetectedFaces", detail: "Ask for at least one face.")
    }
    return try await scan(args.image, call) { picture in
      // A landmarks request alone finds faces with an older detector. That detector misses a face
      // cut off by the edge, gives no pitch and rounds yaw to steps of 45 degrees.
      let find = VNDetectFaceRectanglesRequest()
      try picture.perform(find)
      func area(_ face: VNFaceObservation) -> CGFloat {
        face.boundingBox.width * face.boundingBox.height
      }
      let found = (find.results ?? []).sorted { area($0) > area($1) }
      let faces = Array(found.prefix(limit ?? found.count))
      let details = try picture.details(faces)
      func degrees(_ radians: NSNumber?) -> Double { (radians?.doubleValue ?? 0) * 180 / .pi }
      return DetectedFaces(
        faces: faces.map { face in
          let detail = details[face.uuid]
          return DetectedFace(
            boundingBox: picture.box(face.boundingBox),
            landmarks: detail?.landmarks ?? [],
            // Vision counts a lowered head and a head leaning to its right as positive.
            pose: FacePose(
              yaw: degrees(face.yaw), pitch: 0 - degrees(face.pitch), roll: 0 - degrees(face.roll)),
            faceCaptureQuality: detail?.quality, android: nil)
        }, width: picture.width, height: picture.height)
    }
  }
}

extension Picture {
  fileprivate func details(_ faces: [VNFaceObservation]) throws
    -> [UUID: (landmarks: [FaceLandmark], quality: Double?)]
  {
    #if targetEnvironment(simulator)
      // The simulator's CPU inference puts landmarks beside the features and gives qualities
      // of 0 or 1.
      return [:]
    #else
      guard !faces.isEmpty else { return [:] }
      let shapes = VNDetectFaceLandmarksRequest()
      shapes.inputFaceObservations = faces
      try perform(shapes)
      let rate = VNDetectFaceCaptureQualityRequest()
      rate.inputFaceObservations = shapes.results
      try perform(rate)
      let size = CGSize(width: width, height: height)
      let qualities = Dictionary(
        (rate.results ?? []).map { ($0.uuid, $0.faceCaptureQuality.map(Double.init)) },
        uniquingKeysWith: { first, _ in first })
      return Dictionary(
        (shapes.results ?? []).map { face in
          let marks = face.landmarks
          let regions: [(FaceLandmarkType, VNFaceLandmarkRegion2D?)] = [
            (.eye, marks?.leftEye), (.eye, marks?.rightEye), (.mouth, marks?.outerLips),
            (.nose, marks?.nose),
          ]
          let landmarks = regions.compactMap { type, region in
            region.map {
              FaceLandmark(
                type: type,
                locations: $0.pointsInImage(imageSize: size).map {
                  VisionPoint(x: $0.x, y: height - $0.y)
                })
            }
          }
          return (face.uuid, (landmarks, qualities[face.uuid] ?? nil))
        }, uniquingKeysWith: { first, _ in first })
    #endif
  }
}
