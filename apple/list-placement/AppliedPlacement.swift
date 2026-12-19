/// One list generation owns its input epoch and the total it has already
/// applied in each displacement run (LLP 1172.002.001 D2, D3).
@MainActor class AppliedPlacement {
  let generation: UInt32
  private(set) var sequence: UInt32 = 0, run: UInt32 = 0, epoch: UInt32 = 0
  private(set) var total = 0.0
  var gesture = false
  enum DeferredEnd { case none, held, left }
  var end = DeferredEnd.none
  private(set) var deferred: (run: UInt32, offset: Double)?

  init(_ generation: UInt32) { self.generation = generation }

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
  ) -> (shift: Double, end: Bool, cancelled: Bool)? {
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
    guard !cancelled, !toEnd else { return (0, !cancelled && toEnd, cancelled) }
    let shift = Double(row.total) - (run == row.run ? total : 0)
    (run, total) = (row.run, Double(row.total))
    return (shift, false, false)
  }
}
