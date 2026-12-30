import Foundation
import os

// Publish the immutable bundle once. A worker may ask for its address
// before any window has needed the bundle, or after that window closes.
private let bundledPlan = OSAllocatedUnfairLock<NSData?>(uncheckedState: nil)

func retainedPlan(_: Bundle) -> Data? {
  bundledPlan.withLockUnchecked { plan in
    if plan == nil, let url = Bundle.main.url(forResource: "hello", withExtension: "plan") {
      plan = try? NSData(contentsOf: url, options: .mappedIfSafe)
    }
    return plan.map { Data(referencing: $0) }
  }
}

@_cdecl("exact_mac_bundled_plan")
public func exactBundledPlan(_ count: UnsafeMutablePointer<Int>) -> UnsafeRawPointer? {
  let plan = bundledPlan.withLockUnchecked { $0 }
  count.pointee = plan?.length ?? 0
  return plan?.bytes
}
