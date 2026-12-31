import ExactApp

final class LifeApp {
  func lifeStatus() throws -> String {
    let stream = try Life.events()
    stream.stop()
    switch Life.state() {
    case .foreground: return "foreground"
    case .background: return "background"
    }
  }

  func probeBgTask() async throws -> String {
    do {
      let task = try await Life.beginBackgroundTask(name: "flush")
      if task.id == 0 {
        throw ExactError.code("E_BAD_TASK", "missing task id")
      }
      task.end()
      return "life-ok"
    } catch let err as ExactError
      where err.code == "E_UNSUPPORTED" && err.message.contains("background")
    {
      return "life-ok"
    }
  }
}

let exactApp = exactExport(LifeApp.self, "lifeStatus", "probeBgTask")
