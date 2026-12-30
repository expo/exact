import CryptoKit
import Foundation

private func splitArgument(_ flag: String) -> String? {
  let args = CommandLine.arguments
  guard let index = args.firstIndex(of: flag), index == args.lastIndex(of: flag),
    let value = args.dropFirst(index + 1).first, !value.isEmpty, !value.hasPrefix("--")
  else { return nil }
  return value
}

private let splitDirectory = splitArgument("--exact-settings-dir").map {
  URL(fileURLWithPath: $0, isDirectory: true)
}

// A split can be the only preference in an app without a Contract settings store.
func prepareSplitDirectory() {
  guard let splitDirectory, splitArgument("--exact-probe") != nil else {
    macProbeFailure(
      "provide --exact-probe <report.json> and --exact-settings-dir <dir>" as CFString)
    return
  }
  do {
    try FileManager.default.createDirectory(at: splitDirectory, withIntermediateDirectories: true)
  } catch {
    macProbeFailure("choose a directory for --exact-settings-dir (\(error))" as CFString)
  }
}

struct MacSplitSetting {
  let key: String

  private func file(in directory: URL) -> URL {
    let name = (Bundle.main.bundleIdentifier ?? "") + "\0" + key
    let digest = SHA256.hash(data: Data(name.utf8))
    return directory.appendingPathComponent(digest.map { String(format: "%02x", $0) }.joined())
  }

  var value: Int {
    get {
      guard let splitDirectory else { return UserDefaults.standard.integer(forKey: key) }
      let fd = open(file(in: splitDirectory).path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK)
      if fd < 0 && errno == ENOENT { return 0 }
      if fd >= 0 {
        defer { close(fd) }
        var info = stat()
        var bytes = [UInt8](repeating: 0, count: 20)
        if fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
          info.st_size > 0, info.st_size <= bytes.count,
          read(fd, &bytes, bytes.count) == info.st_size,
          let number = Int(String(decoding: bytes.prefix(Int(info.st_size)), as: UTF8.self))
        {
          return number
        }
      }
      macProbeFailure("could not read --exact-settings-dir, check the split settings" as CFString)
      return 0
    }
    nonmutating set {
      guard let splitDirectory else {
        UserDefaults.standard.set(newValue, forKey: key)
        return
      }
      do {
        try Data(String(newValue).utf8).write(to: file(in: splitDirectory), options: .atomic)
      } catch {
        macProbeFailure(
          "could not save --exact-settings-dir, choose a writable directory (\(error))" as CFString)
      }
    }
  }

  var hidden: Bool {
    get { splitDirectory == nil ? UserDefaults.standard.bool(forKey: key) : value != 0 }
    nonmutating set {
      if splitDirectory == nil {
        UserDefaults.standard.set(newValue, forKey: key)
      } else {
        value = newValue ? 1 : 0
      }
    }
  }
}
