import ExactApp

final class BackgroundApp {
  func scheduleWork() async throws -> String {
    let avail = try await Background.availability()
    let spec = Background.TaskSpec.refresh("bgTick", earliestMs: 5000, requiresNetwork: true)
    try await Background.register("sync", spec: spec)
    return "scheduled:\(avail.lifetime)"
  }

  func readWork() async throws -> String {
    try await Files.Private.readString("bg-status.txt") ?? "pending"
  }

  func cancelWork() async throws -> String {
    try await Background.unregister("sync")
    return "cancelled"
  }

  func bgTick() async throws -> String {
    try await Files.Private.write("bg-status.txt", string: "bg-done")
    return "done"
  }
}

let exactApp = exactExport(BackgroundApp.self, "scheduleWork", "readWork", "cancelWork", "bgTick")
