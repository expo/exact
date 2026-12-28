func deliveryScriptRefusal(_ plan: Data, _ script: () -> Data?) -> String? {
  guard let bytes = script() else { return "missing app.ibc" }
  let loads = bytes.withUnsafeBytes {
    exact_ibex_update_loads($0.bindMemory(to: UInt8.self).baseAddress, $0.count)
  }
  return loads ? nil : "cannot load the update's app.ts"
}
