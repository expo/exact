import ExactModules
import Foundation
import ObjectiveC

extension ExactSDKHost {
  // The coordinator unlinks its snapshot as soon as the accessor returns.
  // Retain only the open descriptor. No later read needs access to the original.
  @_spi(LaunchFile) public nonisolated static func openLaunchFile(_ url: URL) async throws
    -> FileHandle
  {
    guard url.isFileURL else { throw CocoaError(.fileReadUnsupportedScheme) }
    let scoped = url.startAccessingSecurityScopedResource()
    defer { if scoped { url.stopAccessingSecurityScopedResource() } }
    // A directory would become a zip archive under .forUploading.
    var info = stat()
    guard url.withUnsafeFileSystemRepresentation({ lstat($0, &info) }) == 0,
      info.st_mode & S_IFMT == S_IFREG
    else { throw CocoaError(.fileReadUnknown) }
    var file: FileHandle?
    var error: NSError?
    NSFileCoordinator().coordinate(readingItemAt: url, options: .forUploading, error: &error) {
      file = try? FileHandle(forReadingFrom: $0)
    }
    try Task.checkCancellation()
    guard error == nil, let file else { throw CocoaError(.fileReadUnknown) }
    return file
  }

  private static let launchKey = NSObject()
  fileprivate var launchFile: FileHandle? {
    get {
      objc_getAssociatedObject(self, Unmanaged.passUnretained(Self.launchKey).toOpaque())
        as? FileHandle
    }
    set {
      objc_setAssociatedObject(
        self, Unmanaged.passUnretained(Self.launchKey).toOpaque(), newValue,
        .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  @_spi(LaunchFile) public func registerLaunchFile(_ file: FileHandle) throws {
    guard !closed, launchFile == nil else { throw CocoaError(.fileReadNoPermission) }
    launchFile = file
  }
}

@MainActor func closeLaunchFile(_ host: ExactSDKHost) {
  host.launchFile = nil
}

extension ExactModuleContext {
  /// Returns nil for a window opened without a file and empty data at EOF.
  public func readLaunchFile(_ call: CallContext, offset: Int, count: Int) async throws -> Data? {
    let host = try sdk(call, grant: "fs.read doc:/")
    guard let file = host.launchFile else { return nil }
    guard (0...1_048_576).contains(count), offset >= 0, offset <= Int.max - count else {
      throw ModuleCallError.invalidArgument(
        field: "range", detail: "Use a nonnegative file range of at most 1 MiB.")
    }
    let data = try await readRange(file, offset, count)
    guard try sdk(call, grant: "fs.read doc:/").launchFile === file else {
      throw ModuleCallError.cancelled(requestId: call.requestId)
    }
    return data
  }

  // Concurrent reads must not share a seek position.
  private nonisolated func readRange(_ file: FileHandle, _ offset: Int, _ count: Int) async throws
    -> Data
  {
    var data = Data(count: count)
    let n = data.withUnsafeMutableBytes { bytes in
      pread(file.fileDescriptor, bytes.baseAddress, count, off_t(offset))
    }
    guard n >= 0 else { throw CocoaError(.fileReadUnknown) }
    data.count = n
    return data
  }
}
