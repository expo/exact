/// One list generation owns its input epoch and the total it has already
/// applied in each displacement run (LLP 1172.002.001 D2, D3).
@MainActor class AppliedPlacement {
  let generation: UInt32
  private(set) var epoch: UInt32 = 0
  private(set) var sequence: UInt32 = 0
  private var run: UInt32 = 0
  private var total = 0.0
  var gesture = false
  enum DeferredEnd { case none, held, left }
  var end = DeferredEnd.none
  private(set) var deferred: (run: UInt32, offset: Double)?

  init(_ generation: UInt32) { self.generation = generation }

  /// A placement or a gesture can be queued behind a newer edit. Freeze its
  /// identity and cumulative total now. Sample the clip at delivery.
  struct Answer {
    let generation, epoch, sequence, run: UInt32
    let applied: Double
    let cancelled: Bool
  }

  var gestureAnswer: Answer {
    Answer(generation: generation, epoch: epoch, sequence: 0, run: 0, applied: 0, cancelled: false)
  }

  func remainder(_ row: ListPlacementRow) -> Double {
    Double(row.total) - (run == row.run ? total : 0)
  }

  func beginGesture(live: Bool = true) {
    epoch &+= 1
    gesture = live
    end = .none
  }

  /// Wait to answer a live request. Sample travel only for displacements,
  /// using the same adjusted coordinate that the scroll view reports.
  func take(
    _ row: ListPlacementRow?, live: @autoclosure () -> Bool,
    offset: @autoclosure () -> Double, viewport: @autoclosure () -> Double,
    leavingEnd: Bool? = nil
  ) -> (shift: Double, end: Bool, answer: Answer)? {
    guard let row, row.sequence > sequence else {
      end = .none
      deferred = nil
      return nil
    }
    let toEnd = row.kind == 0
    let stale = toEnd && row.input_epoch < epoch
    if deferred?.run != row.run { deferred = nil }
    if !stale && live() {
      if toEnd {
        if end == .none { end = .held }
      } else {
        end = .none
        if deferred == nil { deferred = (row.run, offset()) }
      }
      return nil
    }
    // A reader more than a viewport away has left the anchor's window.
    let left = leavingEnd ?? (end == .left)
    let distance = deferred.map { abs(offset() - $0.offset) } ?? 0
    let cancelled = toEnd ? stale || left : distance > viewport()
    end = .none
    deferred = nil
    sequence = row.sequence
    var shift = 0.0
    if !cancelled && !toEnd {
      shift = remainder(row)
      (run, total) = (row.run, Double(row.total))
    }
    let answer = Answer(
      generation: generation, epoch: epoch, sequence: sequence, run: run,
      applied: total, cancelled: cancelled)
    return (shift, !cancelled && toEnd, answer)
  }
}
