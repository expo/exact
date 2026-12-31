import ExactApp

final class RefreshApp {
  private var n: Int = 1

  func readCounter() -> String {
    "count:\(n)"
  }

  func bumpOne() throws -> String {
    n += 1
    try refresh("readCounter")
    return "bumped:\(n)"
  }

  func bumpAll() throws -> String {
    n += 1
    let handle = try refresher()
    try spawn {
      try? await sleep(milliseconds: 5)
      handle.refreshAll()
    }
    return "bumped-all:\(n)"
  }
}

let exactApp = exactExport(RefreshApp.self, "readCounter", "bumpOne", "bumpAll")
