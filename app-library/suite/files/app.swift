import ExactApp

final class FilesApp {
  func fileOp(_ op: String) async throws -> String {
    switch op {
    case "write":
      try await Files.Private.write("notes/hello.txt", string: "from-files")
      return "wrote"
    case "read":
      return try await Files.Private.readString("notes/hello.txt") ?? "missing"
    case "list":
      return try await Files.Private.list("notes").joined(separator: ",")
    case "remove":
      try await Files.Private.remove("notes/hello.txt")
      return "removed"
    default:
      throw ExactError.code("E_BAD_OP", op)
    }
  }
}

let exactApp = exactExport(FilesApp.self, "fileOp")
