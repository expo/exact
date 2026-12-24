import ExactModules
import Foundation

@main
struct PickedFileTest {
  static func resident() -> UInt64 {
    var info = mach_task_basic_info()
    var count = mach_msg_type_number_t(MemoryLayout.size(ofValue: info) / 4)
    let status = withUnsafeMutablePointer(to: &info) {
      $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
        task_info(mach_task_self_, task_flavor_t(MACH_TASK_BASIC_INFO), $0, &count)
      }
    }
    precondition(status == KERN_SUCCESS)
    return info.resident_size
  }

  @MainActor static func main() async throws {
    let manager = FileManager.default
    let root = manager.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? manager.removeItem(at: root) }
    let tmp = root.appendingPathComponent("tmp")
    try manager.createDirectory(at: tmp, withIntermediateDirectories: true)
    let source = tmp.appendingPathComponent("reader.zip")
    // One stored entry named x with 300 MiB of zeros, written as a sparse file.
    let header = Data(base64Encoded: "UEsDBBQAAAAAAAAAIQDECPttAADAEgAAwBIBAAAAeA==")!
    let directory = Data(
      base64Encoded: "UEsBAhQAFAAAAAAAAAAhAMQI+20AAMASAADAEgEAAAAAAAAAAAAAAAAAAAAAAHg=")!
    let end = Data(base64Encoded: "UEsFBgAAAAABAAEALwAAAB8AwBIAAA==")!
    let offset = UInt64(header.count) + 300 * 1024 * 1024
    try header.write(to: source)
    let writer = try FileHandle(forWritingTo: source)
    try writer.seek(toOffset: offset)
    try writer.write(contentsOf: directory + end)
    try writer.close()
    let files = try PickedFiles.copy([source, source], under: tmp)
    let fields = files.payload.components(separatedBy: "\0")
    let path = fields[0]
    let host = ExactSDKHost()
    let other = ExactSDKHost()
    let module = ExactModuleContext()
    let call = CallContext(
      sessionId: 1, generation: 1, owner: 1, requestId: 1, origin: .app, userActivation: false,
      foreground: true)
    host.registerPickedFiles(files.directory, count: 2)
    func bind(_ service: ExactSDKHost, _ grants: Set<String>) {
      service.retire(1)
      service.begin(call) { true }
      service.bind(module, call, grants: grants)
    }
    func missing(_ name: String) async throws {
      do {
        try await module.withFile(name, for: call) { _ in preconditionFailure() }
      } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
        precondition(error.filePath == nil)
      }
    }
    bind(other, ["fs.read"])
    try await missing(path)
    bind(host, [])
    do {
      try await module.withFile(path, for: call) { _ in preconditionFailure() }
    } catch ModuleCallError.grantDenied(capability: "fs.read") {}
    bind(host, ["fs.read"])
    do {
      try await module.removeFile(path, for: call)
      preconditionFailure()
    } catch ModuleCallError.grantDenied(capability: "fs.write") {}
    for bad in ["app:/tmp/../data/x", "app:/data/x", "app:/tmp/reader.zip"] {
      try await missing(bad)
    }
    let link = files.directory.appendingPathComponent("1")
    try manager.removeItem(at: link)
    try manager.createSymbolicLink(at: link, withDestinationURL: source)
    try await missing(fields[4])
    let before = resident()
    let (folders, started) = AsyncStream<URL>.makeStream()
    let cancelled = Task {
      defer { started.finish() }
      try await module.withFile(path, for: call) { url in
        started.yield(url.deletingLastPathComponent())
        let waiting = AsyncStream<Void> { _ in }
        for await _ in waiting {}
        precondition(Task.isCancelled && FileManager.default.fileExists(atPath: url.path))
        try Task.checkCancellation()
      }
    }
    var iterator = folders.makeAsyncIterator()
    let abandoned = await iterator.next()!
    cancelled.cancel()
    do {
      try await cancelled.value
      preconditionFailure()
    } catch is CancellationError {}
    precondition(!manager.fileExists(atPath: abandoned.path))
    bind(host, ["fs.read", "fs.write"])
    let folder = try await module.withFile(path, for: call) { url in
      precondition(resident() < before + 32 * 1024 * 1024)
      precondition(!FileManager.default.isWritableFile(atPath: url.path))
      try await module.removeFile(path, for: call)
      let reader = try FileHandle(forReadingFrom: url)
      try reader.seek(toOffset: reader.seekToEnd() - 22)
      let trailer = try reader.read(upToCount: 22)
      precondition(trailer == end)
      try reader.seek(toOffset: offset)
      let entries = try reader.read(upToCount: directory.count)
      precondition(entries == directory)
      return url.deletingLastPathComponent()
    }
    precondition(!manager.fileExists(atPath: folder.path))
    print("Read 22 + 47 bytes. Resident before", before, "after", resident())
    precondition(resident() < before + 32 * 1024 * 1024)
    try await missing(path)
    try end.write(to: source)
    let small = try PickedFiles.copy([source], under: tmp)
    host.registerPickedFiles(small.directory, count: 1)
    let data = try await module.readFile(small.payload.components(separatedBy: "\0")[0], for: call)
    precondition(data == end)
  }
}
