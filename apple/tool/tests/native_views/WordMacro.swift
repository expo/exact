import Foundation

let input = FileHandle.standardInput
let output = FileHandle.standardOutput
while let header = try input.read(upToCount: 8), header.count == 8 {
  let size = header.withUnsafeBytes { $0.loadUnaligned(as: Int.self) }
  let request =
    try JSONSerialization.jsonObject(with: input.readData(ofLength: size)) as! [String: Any]
  let reply =
    request["getCapability"] != nil
    ? #"{"getCapabilityResult":{"capability":{"protocolVersion":5}}}"#
    : #"{"expandFreestandingMacroResult":{"expandedSource":"42","diagnostics":[]}}"#
  let data = Data(reply.utf8)
  withUnsafeBytes(of: data.count) { output.write(Data($0)) }
  output.write(data)
}
