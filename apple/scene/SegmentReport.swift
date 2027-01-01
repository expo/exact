import Foundation

#if DEVELOPMENT
  /// Linked with the segmented controls. Only their scene has `grouped_edges`.
  extension Snapshot {
    func reportSegments(_ id: UInt32, joined: Bool) {
      guard !joined, let mounted = node(id), role(id) == .radiogroup,
        let message = segmentFallback(id)
      else {
        segmentWarnings?.active[id] = nil
        return
      }
      let warnings: SegmentWarnings
      if let current = segmentWarnings {
        warnings = current
      } else {
        warnings = SegmentWarnings()
        objc_setAssociatedObject(
          self, SegmentWarnings.key, warnings, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      }
      guard warnings.active[id] != mounted.generation else { return }
      warnings.active[id] = mounted.generation
      FileHandle.standardError.write(Data(message.utf8))
    }

    func segmentFallback(_ id: UInt32) -> String? {
      guard let site: ExactSceneSite = row(id, .site),
        site.grouped_edges & (256 | 1 << 16) == 1 << 16
      else { return nil }
      let label = name(id)
      let group = label.isEmpty ? "node \(id)" : label
      return "Exact warning: \(group) requires segmented-control but shows separate buttons. "
        + "Check the selection, labels, control sizes and adjacent frames, or remove requires.\n"
    }
  }
#endif
