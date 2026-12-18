import AppKit

/// A list's answer to a placement request, or with sequence 0 a notice of its gesture's
/// input epoch. The offset is sampled when it is sent.
struct MacPlacementAnswer {
  weak var view: SceneScrollView?
  let node, generation, sequence, epoch, run: UInt32
  let applied: Double
  let cancelled: Bool
}

struct MacScrollReport {
  weak var view: SceneScrollView?
  let session: UInt64
  let publicationGeneration: UInt32
  let target: ExactSceneTarget
  let offset: Double, maximum: Double
  let across: Bool, interactive: Bool
  var completed: Bool
}

final class MacScrollReports {
  var deferredDocuments: [ObjectIdentifier: FlippedDocumentView] = [:]

  var pending: [UInt32: MacScrollReport] = [:]
  var answers: [MacPlacementAnswer] = []
  var observer: CFRunLoopObserver?
  var needsFlushAfterDrain = false
  var flushingAfterDrain = false
  var quiet: [UInt32: (revision: UInt64, bounds: CGSize, lo: Double, hi: Double)] = [:]
  var skipped = Set<UInt32>()
  var settle = Set<UInt32>()
  var quietHitCount = 0
  var postedCount = 0

  func cancel() {
    if let obs = observer { CFRunLoopObserverInvalidate(obs) }
    observer = nil
    needsFlushAfterDrain = false
    pending.removeAll(keepingCapacity: true)
  }

  func removeNode(_ id: UInt32) {
    pending.removeValue(forKey: id)
    answers.removeAll { $0.node == id }
    quiet.removeValue(forKey: id)
    skipped.remove(id)
    settle.remove(id)
  }
}

@discardableResult
func flushAppScrollReports(_ host: SessionView, beforeDrop: Bool = false) -> Bool {
  guard let reports = host.scrollReportsStorage as? MacScrollReports else { return true }
  guard !reports.flushingAfterDrain else { return false }
  let needsFlush = beforeDrop ? !reports.pending.isEmpty : reports.needsFlushAfterDrain
  guard needsFlush || !reports.answers.isEmpty else { return true }
  reports.flushingAfterDrain = true
  defer { reports.flushingAfterDrain = false }
  host.flushMacScrollReports()
  return reports.pending.isEmpty && reports.answers.isEmpty
}

/// What this view applied of its list's placement requests in one node generation
/// (LLP 1172.002.001 D2, D3). A reused node starts afresh.
struct MacAppliedPlacement {
  let generation: UInt32
  var sequence: UInt32 = 0
  var run: UInt32 = 0
  var total = 0.0
  var epoch: UInt32 = 0
  var gesture = false
  enum DeferredEnd { case none, held, left }
  var end = DeferredEnd.none
  /// The clip offset when a gesture deferred a displacement.
  var deferred: (run: UInt32, offset: CGFloat)?
}

extension SessionView {
  /// Send placement answers in order with the offset a report of each list carries,
  /// so core recognises its echo (LLP 1172.002.001 D2). A full worker queue keeps the rest.
  func flushMacListPlacements() -> Bool {
    guard let session, let snapshot, !scrollReports.answers.isEmpty else { return false }
    var sent = false
    while let answer = scrollReports.answers.first {
      guard let view = answer.view, views[answer.node] === view, view.nodeId == answer.node,
        snapshot.node(answer.node)?.generation == answer.generation
      else {
        scrollReports.answers.removeFirst()
        continue
      }
      let h = snapshot.header
      var target = ExactSceneTarget(
        revision: h.revision, node: answer.node, generation: answer.generation)
      let placed = appListPlaced(
        session, h.session, h.generation, &target, answer.sequence, answer.epoch, answer.run,
        answer.applied, view.mainAxis().offset, answer.cancelled)
      // A direct session records its refusal for the next take.
      guard placed || !macCoreOffMain else { break }
      scrollReports.answers.removeFirst()
      sent = sent || placed
    }
    return sent
  }
}
