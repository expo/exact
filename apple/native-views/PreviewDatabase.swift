import Foundation
import SQLite3

// The session owns the connection. The provider borrows it for the lifetime of its context.
@MainActor private final class PreviewDatabase {
  static let key = unsafeBitCast(PreviewDatabase.self, to: UnsafeRawPointer.self)
  let db: OpaquePointer
  private let channel: FileHandle
  private let requests: DispatchSourceRead

  init(_ channel: FileHandle) throws {
    var handle: OpaquePointer?
    guard sqlite3_open(":memory:", &handle) == SQLITE_OK, let handle else {
      sqlite3_close(handle)
      throw CocoaError(.fileWriteUnknown)
    }
    db = handle
    self.channel = channel
    requests = DispatchSource.makeReadSource(fileDescriptor: channel.fileDescriptor, queue: .main)
    requests.setEventHandler { [weak self] in self?.snapshot() }
  }

  isolated deinit {
    requests.cancel()
    sqlite3_close_v2(db)
  }

  func prepare(_ seed: (OpaquePointer) throws -> Void) throws {
    // A notification for the initial image must not consume a later snapshot request.
    defer { requests.activate() }
    let size = try channel.receive(8).reduce(UInt64(0)) { ($0 << 8) | UInt64($1) }
    if size == 0 {
      try seed(db)
      return
    }
    guard size <= 64 * 1024 * 1024, let bytes = sqlite3_malloc64(size) else {
      throw CocoaError(.fileReadTooLarge)
    }
    do {
      try channel.receive(Int(size)).copyBytes(
        to: bytes.assumingMemoryBound(to: UInt8.self), count: Int(size))
    } catch {
      sqlite3_free(bytes)
      throw error
    }
    let flags = UInt32(SQLITE_DESERIALIZE_FREEONCLOSE | SQLITE_DESERIALIZE_RESIZEABLE)
    guard
      sqlite3_deserialize(
        db, "main", bytes.assumingMemoryBound(to: UInt8.self), Int64(size), Int64(size), flags)
        == SQLITE_OK
    else {
      throw CocoaError(.fileReadCorruptFile)
    }
  }

  private func snapshot() {
    do {
      var request: UInt8 = 0
      let count = recv(channel.fileDescriptor, &request, 1, MSG_DONTWAIT)
      if count < 0 && (errno == EAGAIN || errno == EINTR) { return }
      guard count == 1 else { return requests.cancel() }
      guard sqlite3_get_autocommit(db) != 0 else {
        return try channel.send("Finish the open SQLite transaction and save again.")
      }
      var size: Int64 = 0
      guard let bytes = sqlite3_serialize(db, "main", &size, 0), size > 0 else {
        return try channel.send(
          "Cannot copy the preview database. Create its schema before saving.")
      }
      defer { sqlite3_free(bytes) }
      guard size <= 64 * 1024 * 1024 else {
        return try channel.send(
          "The preview database exceeds 64 MiB. Use a smaller fixture or a file.")
      }
      try channel.send(Data(bytesNoCopy: bytes, count: Int(size), deallocator: .none))
    } catch {
      requests.cancel()
    }
  }
}

extension FileHandle {
  fileprivate static func launcher(_ folder: URL) throws -> FileHandle {
    var address = sockaddr_un()
    address.sun_family = sa_family_t(AF_UNIX)
    address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
    let path = Array(folder.appendingPathComponent("database").path.utf8) + [0]
    guard path.count <= MemoryLayout.size(ofValue: address.sun_path) else {
      throw CocoaError(.fileReadInvalidFileName)
    }
    withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: path) }
    let fd = socket(AF_UNIX, SOCK_STREAM, 0)
    guard fd >= 0 else { throw POSIXError(.EMFILE) }
    let channel = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
    var yes: Int32 = 1
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, socklen_t(MemoryLayout.size(ofValue: yes)))
    let result = withUnsafePointer(to: &address) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
        connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
      }
    }
    guard result == 0 else { throw POSIXError(.ECONNREFUSED) }
    return channel
  }

  fileprivate func receive(_ count: Int) throws -> Data {
    var data = Data()
    while data.count < count {
      guard let part = try read(upToCount: count - data.count), !part.isEmpty else {
        throw POSIXError(.ECONNRESET)
      }
      data.append(part)
    }
    return data
  }

  fileprivate func send(_ message: String) throws {
    try send(Data((message.isEmpty ? "Preview setup failed." : message).utf8), failed: true)
  }

  fileprivate func send(_ data: Data, failed: Bool = false) throws {
    var size = (failed ? -Int64(data.count) : Int64(data.count)).bigEndian
    try write(contentsOf: withUnsafeBytes(of: &size) { Data($0) })
    try write(contentsOf: data)
  }
}

extension ExactModuleContext {
  var previewDatabase: OpaquePointer? {
    (objc_getAssociatedObject(self, PreviewDatabase.key) as? PreviewDatabase)?.db
  }
}

@MainActor public func preparePreviewDatabase(
  _ owner: AnyObject, _ context: ExactModuleContext, _ type: ExactModule.Type
) {
  let key = PreviewDatabase.key
  var channel: FileHandle?
  do {
    let store: PreviewDatabase
    if let existing = objc_getAssociatedObject(owner, key) as? PreviewDatabase {
      store = existing
    } else {
      guard let folder = context.developmentDataDirectory else { throw CocoaError(.fileNoSuchFile) }
      let connection = try FileHandle.launcher(folder)
      channel = connection
      store = try PreviewDatabase(connection)
      try store.prepare(SEED)
      objc_setAssociatedObject(owner, key, store, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      try connection.send(Data())
    }
    if type == PROVIDER.self {
      objc_setAssociatedObject(context, key, store, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  } catch {
    try? channel?.send(String(describing: error))
    exit(EXIT_FAILURE)
  }
}
