import Foundation
import UniformTypeIdentifiers

let shareNames = ["link", "name", "body"]

@main struct SharePageTest {
  static let address = "https://example.org/a+b?x=1&y=%26z#part-2"
  static let all = ["url", "title", "text"]

  static func item(_ values: Any..., title: String? = nil) -> NSExtensionItem {
    let item = NSExtensionItem()
    if let title { item.attributedTitle = NSAttributedString(string: title) }
    item.attachments = values.map { value in
      switch value {
      case let url as URL: NSItemProvider(object: url as NSURL)
      case let text as String: NSItemProvider(object: text as NSString)
      default: fatalError()
      }
    }
    return item
  }

  @MainActor static func main() async throws {
    let link = URL(string: address)!
    let inbox = try ShareInbox.shared(shareGroup)
    try inbox.save("an older share")
    for shared in [
      item(link, title: "One + two & three"),
      item("Read this", link),
      item("Only text"),
    ] {
      let page = await SharePage(shared, parts: all)
      try inbox.save(page!.record)
    }
    let screen = ScreenController()
    let session = SessionView()
    screen.soleSession = session
    for _ in 0..<5 { await receiveSharedText(screen, foreground: true)?.value }
    session.opened.forEach { print($0) }
    let left = try inbox.pending().count
    precondition(session.opened.count == 4 && left == 0, "each share opens once")

    func refuses(_ shared: NSExtensionItem, _ parts: [String] = all) async {
      let page = await SharePage(shared, parts: parts)
      precondition(page == nil, "\(page!)")
    }
    for address in [
      "file:///private/notes.txt", "mailto:someone@example.org", "https://name@example.org/",
      "https://:word@example.org/",
    ] {
      await refuses(item(URL(string: address)!, "Read this"))
    }
    await refuses(item(title: "A title alone"))
    await refuses(item("Only text"), ["url", "title"])
    await refuses(item("one", "two"))

    let addressOnly = await SharePage(item(link, "Read this", title: "Title"), parts: ["url"])
    precondition(addressOnly?.record == "\0\(address)\0\0")
    let titled = await SharePage(item(link, title: "Title"), parts: ["title"])
    precondition(titled?.record == "\0\0Title\0")

    let person = "\u{1F469}\u{200D}\u{1F680}"
    let edge = String(repeating: "a", count: 4095)
    precondition(SharePage.shortened(edge + person) == edge)
    precondition(SharePage.shortened(edge + "b" + person) == edge + "b")
    precondition(SharePage.shortened("a\0b") == "ab")
  }
}
