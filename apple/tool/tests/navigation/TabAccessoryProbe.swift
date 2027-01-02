import UIKit

struct ExactContentOwnerId: Equatable {
  let node, generation: UInt32
}

struct ExactOwnerSample {
  var width: Float = 0
  var height: Float = 0
  var cover: UInt8 = 0
}

final class AccessoryReports {
  var samples: [ExactOwnerSample?] = []
  var owners: [ExactContentOwnerId] = []
  var result: Int32 = 1
  var takes = 0
  var refusal: String?
}

func exact_session_update_owner(
  _ reports: AccessoryReports, _ owner: ExactContentOwnerId,
  _ sample: UnsafePointer<ExactOwnerSample>?
) -> Int32 {
  reports.owners.append(owner)
  reports.samples.append(sample?.pointee)
  return reports.result
}

extension SessionView {
  var session: AccessoryReports? { acknowledgement as? AccessoryReports }
  func sessionError() -> String { "allocation refused" }
  func refuse(_ error: String) { session?.refusal = error }
  func take() { session?.takes += 1 }
}

@main @MainActor
struct TabAccessoryProbe {
  static func main() {
    guard #available(iOS 26, *) else {
      print("ACCESSORY_SKIPPED")
      return
    }
    let window = UIWindow(frame: UIScreen.main.bounds)
    let tabs = UITabBarController()
    let host = SessionView()
    let reports = AccessoryReports()
    host.acknowledgement = reports
    let scene = Snapshot()
    host.snapshot = scene
    host.views[5] = UIView()
    let bar = TabBarHost.ensure(on: host)
    func layout(_ width: CGFloat) {
      bar.syncAccessory(accessoryId: 5, tbc: tabs, on: host)
      let wrap = bar.accessoryWrapper!
      if wrap.window == nil { window.addSubview(wrap) }
      wrap.bounds.size = CGSize(width: width, height: 44)
      wrap.setNeedsLayout()
      wrap.layoutIfNeeded()
    }
    func drain() {
      var done = false
      DispatchQueue.main.async { done = true }
      while !done { RunLoop.main.run(mode: .default, before: .distantFuture) }
    }
    func check(_ ok: Bool, _ message: String) {
      if !ok {
        fputs(message + "\n", stderr)
        exit(2)
      }
    }

    layout(240)
    bar.releaseAccessory()
    drain()
    check(reports.samples.isEmpty, "released before layout completed")
    layout(280)
    layout(300)
    check(reports.samples.isEmpty, "reentered layout")
    drain()
    let sample = reports.samples.first ?? nil
    check(
      reports.takes == 1 && reports.samples.count == 1 && sample?.width == 300
        && sample?.height == 44 && sample?.cover == 1, "wrong capsule report")
    layout(300)
    drain()
    check(reports.samples.count == 1, "reported unchanged bounds")
    layout(220)
    scene.generation += 1
    drain()
    check(reports.samples.count == 1, "reported retired generation")
    // A recycled row can keep both its view and its node number.
    layout(300)
    drain()
    let owner = ExactContentOwnerId(node: 5, generation: scene.generation)
    check(reports.owners.count == 2 && reports.owners.last == owner, "lost recycled allocation")
    bar.releaseAccessory()
    drain()
    check(
      reports.owners.count == 3 && reports.owners.last == owner && reports.samples[2] == nil
        && reports.takes == 3, "missing withdrawal")
    reports.result = -1
    layout(300)
    drain()
    check(reports.refusal == "allocation refused" && reports.takes == 3, "ignored refusal")
    print("ACCESSORY_PASSED")
  }
}
