import Foundation

@MainActor
final class PulseSubscription {
  private let display = PulseDisplay(.connecting)
  private let timeout: Duration
  private var deadline: Task<Void, Never>?
  private var pending = false

  init(timeout: Duration = .seconds(12)) { self.timeout = timeout }

  func open(onClose: @escaping @MainActor () -> Void = {}) -> AsyncStream<PulseReading> {
    renewDeadline()
    return display.open(onClose: onClose)
  }

  private func renewDeadline() {
    deadline?.cancel()
    let expires = ContinuousClock.now + timeout
    deadline = Task { [weak self] in
      do { try await Task.sleep(until: expires, clock: .continuous) } catch { return }
      if !Task.isCancelled { self?.end() }
    }
  }

  func follow(
    active: @escaping () -> Bool, reachable: @escaping () -> Bool,
    send: @escaping (Data, @escaping @MainActor (Data) -> Void) -> Void
  ) {
    guard deadline != nil else { return }
    guard reachable() else {
      if pending || display.latest.phase != .connecting { end() }
      return
    }
    guard active(), !pending else { return }
    pending = true
    send(display.latest.request) { [weak self] data in
      guard let self, deadline != nil else { return }
      guard let pulse = try? JSONDecoder().decode(Pulse.self, from: data) else { return end() }
      if pulse.phase == .stopped || pulse.phase == .failed { return end(pulse) }
      if pulse.revision != display.latest.revision { display.show(pulse) }
      pending = false
      renewDeadline()
      follow(active: active, reachable: reachable, send: send)
    }
  }

  func end(_ final: Pulse = Pulse(.disconnected)) {
    guard let deadline else { return }
    deadline.cancel()
    self.deadline = nil
    display.show(final)
    display.close()
  }
}
