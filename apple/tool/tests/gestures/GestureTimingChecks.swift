import UIKit

@MainActor final class GestureTimingChecks {
  init(_ host: SessionView) {
    DispatchQueue.main.async { self.exercise(host) }
  }

  private func exercise(_ host: SessionView) {
    func view(_ name: String) -> UIView {
      host.views.values.first { $0.accessibilityIdentifier == name }!
    }
    let photo = view("photo")
    let card = view("card")
    let button = view("move") as! UIControl
    func move(to target: Float, then sample: @escaping () -> Void) {
      button.sendActions(for: .touchUpInside)
      func afterRevision() {
        let row: ExactSceneTransform? = host.snapshot?.row(UInt32(photo.tag), .transform)
        if row?.tx == target {
          sample()
        } else {
          DispatchQueue.main.asyncAfter(deadline: .now() + 0.01, execute: afterRevision)
        }
      }
      DispatchQueue.main.async(execute: afterRevision)
    }

    // A layer animation can hide a correct gesture sample until the animation ends.
    func competing() -> Bool {
      photo.layer.animation(forKey: "exact.transform.translation.x") != nil
    }
    let mounted = photo.transform.tx
    let onMount = competing()
    move(to: 150) {
      let immediate = card.transform.tx
      let onEdit = competing()
      let fading = photo.layer.animation(forKey: "exact.opacity") != nil
      GestureSessionHost.forHost(host).display(at: CACurrentMediaTime() + 5)
      let midpoint = photo.transform.tx
      move(to: 50) {
        let samples: [String: Any] = [
          "mounted": mounted, "competing": onMount || onEdit, "fade": fading,
          "card": immediate, "midpoint": midpoint, "stopped": photo.transform.tx,
        ]
        let url = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
          .appendingPathComponent("timing.json")
        try! JSONSerialization.data(withJSONObject: samples).write(to: url, options: .atomic)
      }
    }
  }
}
