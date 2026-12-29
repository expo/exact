import Foundation

struct Pulse: Codable {
  enum Phase: String, Codable {
    case idle, starting, waiting, live, stopped, failed, connecting, disconnected
  }

  let revision: UUID
  let phase: Phase
  let bpm: Double
  let measured: Date?

  init(_ phase: Phase, bpm: Double = 0, measured: Date? = nil) {
    revision = UUID()
    self.phase = phase
    self.bpm = bpm
    self.measured = measured
  }

  func reading(at now: Date) -> PulseReading {
    let age = measured.map { max(0, floor(now.timeIntervalSince($0))) } ?? 0
    return PulseReading(
      state: age >= 10 ? "stale" : phase.rawValue, bpm: bpm, ageSeconds: age)
  }

  // The phone sends only the revision it has seen, never a measurement.
  static let prefix = Data("pulse/1/".utf8)
  var request: Data { Self.prefix + Data(revision.uuidString.utf8) }
}

@MainActor
final class PulseDisplay {
  private var output: AsyncStream<PulseReading>.Continuation?
  private var timer: Task<Void, Never>?
  private(set) var latest: Pulse
  var visible = true {
    didSet { if visible != oldValue { show(latest) } }
  }

  init(_ initial: Pulse.Phase) { latest = Pulse(initial) }

  func open(onClose: @escaping @MainActor () -> Void = {}) -> AsyncStream<PulseReading> {
    let (stream, sink) = AsyncStream<PulseReading>.makeStream(bufferingPolicy: .bufferingNewest(1))
    close()
    output = sink
    sink.onTermination = { _ in Task { @MainActor in onClose() } }
    show(latest)
    return stream
  }

  func show(_ pulse: Pulse) {
    latest = pulse
    timer?.cancel()
    guard visible, let output else { return }
    output.yield(pulse.reading(at: Date()))
    guard pulse.measured != nil else { return }
    timer = Task {
      while !Task.isCancelled {
        do { try await Task.sleep(for: .seconds(1)) } catch { return }
        if case .terminated = output.yield(pulse.reading(at: Date())) { return }
      }
    }
  }

  func close() {
    timer?.cancel()
    output?.finish()
    output = nil
  }
}
