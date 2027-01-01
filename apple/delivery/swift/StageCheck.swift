@inline(__always) private func deliveryAdmitsScript<T>(
  _ host: T, _ sequence: UInt64, _ digest: UnsafeBufferPointer<UInt8>
) -> Bool { true }

func deliveryAdmitsStage(
  _ host: UnsafeMutableRawPointer, _ sequence: UInt64,
  _ digest: UnsafeBufferPointer<UInt8>
) -> Bool {
  let accepted = exact_delivery_check_plan(host, sequence, digest.baseAddress, digest.count) {
    bytes, count in
    guard let bytes else { return false }
    let data = Data(
      bytesNoCopy: UnsafeMutableRawPointer(mutating: bytes), count: count, deallocator: .none)
    guard let reason = deliveryStageRefusal(data) else { return true }
    NSLog("ExactDelivery: session refused the update: %@", reason)
    return false
  }
  return accepted && deliveryAdmitsScript(host, sequence, digest)
}
