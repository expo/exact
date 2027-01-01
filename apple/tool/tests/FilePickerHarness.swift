let owner = NSObject()
for list in [
  ".zip", "application/zip", ".zip,application/x-unknown-thing", ".zip,APPLICATION/X-UNKNOWN-THING",
] {
  let types = PickedFiles.types(list, owner: owner)
  precondition(types == [.zip] && !UTType.pdf.conforms(to: types[0]))
}
precondition(PickedFiles.types(".x-unknown-thing") == [.data])
precondition(PickedFiles.types("audio/*,video/*") == [.audio, .movie])
precondition(PickedFiles.types(" image/*, .PNG, text/plain ") == [.image, .png, .plainText])
precondition(PickedFiles.types("") == [.data])

let mp4 = PickedFiles.types(".mp4, .MP4, video/mp4")
precondition(mp4.contains(.mpeg4Movie) && mp4.contains(.mpeg4Audio))
precondition(Set(mp4).count == mp4.count)
precondition(!mp4.contains { UTType.pdf.conforms(to: $0) })

let manager = FileManager.default
let root = manager.temporaryDirectory.appendingPathComponent(UUID().uuidString)
try manager.createDirectory(at: root, withIntermediateDirectories: true)
defer { try? manager.removeItem(at: root) }
let source = root.appendingPathComponent("a,橙\nfile.png")
let data = Data([1, 2, 3])
try data.write(to: source)
let selection = try PickedFiles.copy([source, source], under: root)
let fields = selection.payload.components(separatedBy: "\0")
precondition(fields.count == 8)
for i in 0..<2 {
  precondition(fields[4 * i] == "app:/tmp/picked/\(selection.directory.lastPathComponent)/\(i)")
  precondition(fields[4 * i + 1] == source.lastPathComponent)
  precondition(fields[4 * i + 2] == "image/png" && fields[4 * i + 3] == "3")
  let saved = try Data(contentsOf: selection.directory.appendingPathComponent(String(i)))
  precondition(saved == data)
}
let limit = 1 << 53
precondition((try? PickedFiles.Part.checkedSize(limit - 1)) == limit - 1)
precondition((try? PickedFiles.Part.checkedSize(limit)) == nil)
let link = root.appendingPathComponent("link")
try manager.createSymbolicLink(at: link, withDestinationURL: source)
for urls in [
  [], [source, root], [source, link], [source, root.appendingPathComponent("missing")],
] {
  do {
    _ = try PickedFiles.copy(urls, under: root)
    fatalError("unexpected import")
  } catch {}
}
let kept = try manager.contentsOfDirectory(
  atPath: selection.directory.deletingLastPathComponent().path)
precondition(kept == [selection.directory.lastPathComponent])
let second = root.appendingPathComponent("missing")
try data.write(to: second)
let retry = try PickedFiles.copy([source, second], under: root)
precondition(retry.paths.count == 2 && retry.directory != selection.directory)
let previous = try Data(contentsOf: selection.directory.appendingPathComponent("0"))
precondition(previous == data)

class UIViewController {}
final class UIDocumentPickerViewController: UIViewController {}
struct NativeTarget {}

// The presenter can dismiss and release a picker without a delegate callback.
var dismissed: UIDocumentPickerViewController? = UIDocumentPickerViewController()
let abandoned = DocumentRequest(dismissed!, NativeTarget(), FileFolder(0, ""))
precondition(abandoned.active)
dismissed = nil
precondition(!abandoned.active)

var picked: UIDocumentPickerViewController? = UIDocumentPickerViewController()
let selectionRequest = DocumentRequest(picked!, NativeTarget(), FileFolder(0, ""))
precondition(!selectionRequest.beginImport(UIDocumentPickerViewController()))
precondition(selectionRequest.beginImport(picked!))
precondition(!selectionRequest.beginImport(picked!))
picked = nil
precondition(selectionRequest.active)

let album = root.appendingPathComponent("photos")
let nested = album.appendingPathComponent("2026")
try manager.createDirectory(at: nested, withIntermediateDirectories: true)
let names = (0..<30).map { index in
  (index.isMultiple(of: 2) ? "2026/" : "") + "\(index)." + (index.isMultiple(of: 3) ? "jpg" : "txt")
}.sorted()
for name in names.reversed() { try data.write(to: album.appendingPathComponent(name)) }
try manager.createSymbolicLink(at: album.appendingPathComponent("loop"), withDestinationURL: root)
let locked = album.appendingPathComponent("locked")
try manager.createDirectory(at: locked, withIntermediateDirectories: false)
try data.write(to: locked.appendingPathComponent("secret.jpg"))
try manager.setAttributes([.posixPermissions: 0o444], ofItemAtPath: locked.path)
defer { try? manager.setAttributes([.posixPermissions: 0o700], ofItemAtPath: locked.path) }
let denied = album.appendingPathComponent("private.jpg")
try data.write(to: denied)
try manager.setAttributes([.posixPermissions: 0], ofItemAtPath: denied.path)
for accept in ["", "image/*", ".TXT", ".zip", ".jpeg"] {
  let filter = FileFolder(512, accept)
  let copy = try filter.copy([album], to: PickedFiles.directory(under: root))
  let expected = names.filter { name in
    accept.isEmpty || name.hasSuffix(accept == "image/*" ? ".jpg" : accept.lowercased())
  }
  let parts = copy.payload.components(separatedBy: "\0")
  precondition(copy.paths.count == expected.count)
  if expected.isEmpty {
    precondition(copy.payload == "\0" && !manager.fileExists(atPath: copy.directory.path))
  }
  for (index, name) in expected.enumerated() {
    precondition(parts[4 * index + 1] == "photos/" + name)
    let saved = try Data(contentsOf: copy.directory.appendingPathComponent(String(index)))
    precondition(saved == data)
  }
}

let all = FileFolder(512, "")
let target = PickedFiles.directory(under: root)
do {
  _ = try all.copy([URL(fileURLWithPath: "/", isDirectory: true)], to: target)
  fatalError("accepted the file system root")
} catch {
  precondition(FileFolder.failure(error).isEmpty && !manager.fileExists(atPath: target.path))
}

try data.write(to: album.appendingPathComponent("recording.mp4"))
for filter in ["audio/*", "audio/mp4", "video/*"] {
  let copy = try FileFolder(512, filter).copy([album], to: PickedFiles.directory(under: root))
  precondition(copy.paths.map(\.suffix) == ["mp4"], filter)
}
