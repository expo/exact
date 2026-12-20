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
  private(set) var deferred = false
  private var deferredOffset: Double?
  private var gestureOffset: Double?
  private var deferredWasReported = false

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

  func beginGesture(live: Bool = true, offset: Double? = nil) {
    epoch &+= 1
    gesture = live
    end = .none
    gestureOffset = offset
    deferredOffset = nil
    deferredWasReported = false
  }

  /// Wait for core to process the final position before applying a live
  /// displacement. The edit can predate delivery by several scroll samples.
  func take(
    _ row: ListPlacementRow?, live: @autoclosure () -> Bool,
    leavingEnd: Bool? = nil, offset: Double? = nil, reportedOffset: Double? = nil,
    viewport: Double? = nil
  ) -> (shift: Double, end: Bool, answer: Answer)? {
    guard let row, row.sequence > sequence else {
      end = .none
      deferred = false
      deferredOffset = nil
      deferredWasReported = false
      return nil
    }
    let toEnd = row.kind == 0
    let stale = toEnd && row.input_epoch < epoch
    if gesture && !deferredWasReported,
      let gestureOffset, let offset, let reportedOffset,
      abs(offset - reportedOffset) <= 1e-6, abs(offset - gestureOffset) <= 1e-6
    {
      deferredOffset = gestureOffset
      deferredWasReported = true
    }
    let departed = gesture && !toEnd && deferredOffset.map { origin in
      let travelOrigin = deferredWasReported ? (gestureOffset ?? origin) : origin
      return viewport.map { port in
        // An unreported first sample is a local departure check. Once that
        // sample is farther away, the planner's retained decision owns it.
        let withinLocalWindow = !deferredWasReported && origin < port * 2
        return withinLocalWindow
          && abs((reportedOffset ?? offset ?? travelOrigin) - travelOrigin) > port
      } ?? false
    } ?? false
    let wait = !stale && live()
    deferred = wait && !toEnd
    if deferred && deferredOffset == nil {
      deferredOffset = offset
      if let offset, let reportedOffset {
        deferredWasReported = abs(offset - reportedOffset) <= 1e-6
      }
    }
    if wait {
      if toEnd {
        if end == .none { end = .held }
      } else {
        end = .none
      }
      return nil
    }
    let cancelled = departed || (toEnd && (stale || (leavingEnd ?? (end == .left))))
    end = .none
    sequence = row.sequence
    var shift = 0.0
    if !cancelled && !toEnd {
      let keepStart = deferredOffset.map { $0 > 0 } ?? true
      shift = keepStart ? remainder(row) : 0
      (run, total) = (row.run, Double(row.total))
    }
    deferredOffset = nil
    deferredWasReported = false
    let answer = Answer(
      generation: generation, epoch: epoch, sequence: sequence, run: run,
      applied: total, cancelled: cancelled)
    return (shift, !cancelled && toEnd, answer)
  }
}
