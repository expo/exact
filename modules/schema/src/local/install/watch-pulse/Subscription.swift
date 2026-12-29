import Foundation

@MainActor
final class PulseSubscription {
  let display = PulseDisplay(.connecting)
  private var deadline: Task<Void, Never>?
  private var ended = false
  var started: Bool { deadline != nil }

  func follow(_ send: @escaping (Data, @escaping @MainActor (Data) -> Void) -> Void) {
    guard !ended, deadline == nil else { return }
    deadline = Task { [weak self] in
      do { try await Task.sleep(for: .seconds(12)) } catch { return }
      self?.end()
    }
    send(display.latest.request) { [weak self] data in
      guard let self, !ended else { return }
      guard let pulse = try? JSONDecoder().decode(Pulse.self, from: data) else { return end() }
      deadline?.cancel()
      deadline = nil
      if pulse.phase == .stopped || pulse.phase == .failed { return end(pulse) }
      if pulse.revision != display.latest.revision { display.show(pulse) }
      follow(send)
    }
  }

  func end(_ final: Pulse = Pulse(.disconnected)) {
    guard !ended else { return }
    ended = true
    deadline?.cancel()
    display.show(final)
    display.close()
  }
}
