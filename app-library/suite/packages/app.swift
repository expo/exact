import ExactApp
import ExactPackages

final class PackagesApp {
  func probePackages() async throws -> String {
    async let info = ExactPackages.Device.getInfo()
    async let net = ExactPackages.Device.getNetwork()
    let (i, n) = try await (info, net)
    return "\(i.os):\(Int64(i.logicalCpus)):\(n.connection.rawValue):\(Int64(n.revision))"
  }

  func probeRefusal() async throws -> String {
    do {
      _ = try await ExactPackages.Device.getNetwork()
      return "unexpected-ok"
    } catch let err as ExactError {
      return "refused:\(err.code)"
    }
  }
}

let exactApp = exactExport(PackagesApp.self, "probePackages", "probeRefusal")
