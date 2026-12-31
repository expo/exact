import ExactApp

final class TransferApp {
  func transferOp(_ op: String) async throws -> String {
    switch op {
    case "start":
      let events = try HTTP.transferEvents()
      let info = try await HTTP.backgroundDownload(
        "https://api.example.test/archive.bin",
        to: "archive.bin"
      )
      .id("bg-1")
      .start()
      if info.state == .completed {
        return "\(info.id):\(info.status ?? 200):\(info.bytesDone)"
      }
      for await ev in events {
        switch ev {
        case .completed(let id, let status, let bytesDone, _, _) where id == "bg-1":
          return "\(id):\(status):\(bytesDone)"
        case .failed(let id, let error) where id == "bg-1":
          throw ExactError.code("E_TRANSFER", error)
        default:
          break
        }
      }
      throw ExactError.code("E_TRANSFER", "transfer stream ended")
    case "find":
      guard let found = try await HTTP.backgroundTransfer("bg-1") else {
        throw ExactError.code("E_MISSING", "bg-1 missing after reload")
      }
      let list = try await HTTP.backgroundTransfers()
      guard list.contains(where: { $0.id == "bg-1" }) else {
        throw ExactError.code("E_MISSING", "bg-1 missing from list")
      }
      let body = try await Files.Private.readString("archive.bin") ?? ""
      return "found:\(found.state.rawValue):\(body)"
    case "cancel":
      _ = try await HTTP.backgroundDownload(
        "https://api.example.test/slow.bin",
        to: "slow.bin"
      )
      .id("bg-2")
      .start()
      let ok = try await HTTP.cancelBackgroundTransfer("bg-2")
      guard ok else {
        throw ExactError.code("E_CANCEL", "cancel returned false")
      }
      let found = try await HTTP.backgroundTransfer("bg-2")
      guard found?.state == .cancelled else {
        throw ExactError.code("E_CANCEL", "transfer not marked cancelled")
      }
      return "cancelled"
    default:
      throw ExactError.code("E_BAD_OP", op)
    }
  }
}

let exactApp = exactExport(TransferApp.self, "transferOp")
