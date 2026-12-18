import CryptoKit
import os

private let settingsFlag = "--exact-settings-dir"
private let settingsFailure = Notification.Name("ExactProbeSettingsFailure")
private func probePath(_ flag: String) -> URL? {
  let args = CommandLine.arguments
  guard let i = args.firstIndex(of: flag), i + 1 < args.count,
    !args[i + 1].isEmpty, !args[i + 1].hasPrefix("--"),
    !args.dropFirst(i + 1).contains(flag)
  else { return nil }
  return URL(fileURLWithPath: args[i + 1])
}
private let settingsDirectory = probePath(settingsFlag)

// The engine can save on its worker. Record a refusal synchronously, before
// the turn settles and the primary window publishes its report.
private final class ProbeFailure: NSObject {
  let message = OSAllocatedUnfairLock(initialState: nil as String?)

  @objc func record(_ note: Notification) {
    let reason = note.object as? String
    message.withLock { $0 = $0 ?? reason }
  }
}

@MainActor func macProbeSettingsError(_ view: SessionView) -> String? {
  guard CommandLine.arguments.contains(settingsFlag) else { return nil }
  let key = unsafeBitCast(ProbeFailure.self, to: UnsafeRawPointer.self)
  if let failure = objc_getAssociatedObject(view, key) as? ProbeFailure {
    return failure.message.withLock { $0 }
  }
  guard probePath("--exact-probe") != nil, let settingsDirectory else {
    return "provide --exact-probe <report.json> and \(settingsFlag) <dir>"
  }
  do {
    try FileManager.default.createDirectory(
      at: settingsDirectory, withIntermediateDirectories: true)
  } catch {
    return "choose a directory for \(settingsFlag) (\(error.localizedDescription))"
  }
  let failure = ProbeFailure()
  NotificationCenter.default.addObserver(
    failure, selector: #selector(ProbeFailure.record), name: settingsFailure, object: nil)
  objc_setAssociatedObject(view, key, failure, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  return nil
}

@_cdecl("exact_mac_probe_settings")
public func exactMacProbeSettings() -> Bool { settingsDirectory != nil }

private func settingsFile(_ key: CFString) -> URL {
  // Hash the domain and preference key together so even case-insensitive
  // filesystems preserve distinct slots and app identifiers.
  let name = (Bundle.main.bundleIdentifier ?? "") + "\0" + (key as String)
  let digest = SHA256.hash(data: Data(name.utf8)).map { String(format: "%02x", $0) }.joined()
  return settingsDirectory!.appendingPathComponent(digest)
}

@_cdecl("exact_mac_probe_load")
public func macProbeLoad(_ key: CFString, _ bytes: UnsafeMutablePointer<UInt8>, _ limit: Int)
  -> Int
{
  let fd = open(settingsFile(key).path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK)
  if fd < 0 && errno == ENOENT { return 0 }
  defer { if fd >= 0 { close(fd) } }
  var info = stat()
  if fd >= 0, fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG {
    if info.st_size > limit { return 0 }
    if read(fd, bytes, limit) == info.st_size { return Int(info.st_size) }
  }
  NotificationCenter.default.post(
    name: settingsFailure, object: "could not read \(settingsFlag), check the settings files")
  return 0
}

@_cdecl("exact_mac_probe_save")
public func macProbeSave(
  _ key: CFString, _ bytes: UnsafePointer<UInt8>, _ count: Int, _ limit: Int
) {
  if count <= limit,
    (try? Data(bytes: bytes, count: count).write(to: settingsFile(key), options: .atomic)) != nil
  {
    return
  }
  NotificationCenter.default.post(
    name: settingsFailure,
    object: "could not save \(settingsFlag), check the directory and \(limit)-byte limit")
}
