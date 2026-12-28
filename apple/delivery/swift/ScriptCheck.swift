func deliveryScriptRefusal(_: DeliveryHost, _ read: () throws -> Data?) -> String? {
  guard let script = try? read() else { return "missing app.ibc" }
  let accepted = script.withUnsafeBytes {
    exact_ibex_update_without_store($0.bindMemory(to: UInt8.self).baseAddress, $0.count)
  }
  return accepted ? nil : "Invalid app.ibc or missing exact:secrets store. Rebuild the app."
}
