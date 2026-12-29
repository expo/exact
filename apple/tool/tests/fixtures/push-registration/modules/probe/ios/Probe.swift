import ExactAppModules
import UIKit

final class ProbeModule: ExactModule {
  private var events: [[Int]] = []

  func pushRegistration(_ result: Result<Data, Error>) {
    switch result {
    case .success(let token): events.append(token.map(Int.init))
    case .failure(let error): events.append([(error as NSError).code])
    }
    try! JSONEncoder().encode(events).write(
      to: URL.documentsDirectory.appending(path: "registrations.json"))
  }

  override class var views: [String: ExactNativeFactory] {
    [Probe.tag: Probe.factory { _, events in Probe(events: events) }]
  }
}

private final class Probe: LocalProbe_ProbeView {
  let label = UILabel()
  override var view: UIView { label }
  override func update(_ props: Props) { label.text = props.title }
}
