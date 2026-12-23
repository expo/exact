import UIKit

@MainActor func receiveSharedText(_ screen: ScreenController) {
  Task.detached { [weak screen] in
    do {
      let inbox = try ShareInbox(group: shareGroup)
      guard let file = try inbox.pending().min(by: { $0.lastPathComponent < $1.lastPathComponent })
      else { return }
      // A second foreground transition can race delivery of the first.
      let handle = try FileHandle(forReadingFrom: file)
      defer { try? handle.close() }
      guard flock(handle.fileDescriptor, LOCK_EX | LOCK_NB) == 0,
        FileManager.default.fileExists(atPath: file.path),
        let data = try handle.read(upToCount: 65537), data.count <= 65536,
        let text = String(data: data, encoding: .utf8),
        let value = text.addingPercentEncoding(
          withAllowedCharacters: CharacterSet(
            charactersIn:
              "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~"))
      else { return }
      let opened = await MainActor.run { [weak screen] in
        guard let screen, let window = screen.viewIfLoaded?.window,
          let scene = window.windowScene, scene.activationState != .background
        else { return false }
        window.layoutIfNeeded()
        guard let view = screen.soleSession, view.session != nil else { return false }
        view.open(sharePrefix + value)
        return view.failure == nil
      }
      if opened { try FileManager.default.removeItem(at: file) }
    } catch {
      NSLog("Cannot deliver shared text. Check the App Group and reopen the app.")
    }
  }
}
