NSApplication.shared.setActivationPolicy(.prohibited)
let frame = NSRect(x: 0, y: 0, width: 160, height: 40)
let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: true)
let host = SessionView()
let field = SceneTextField(nodeId: 7, frame: frame)
field.host = host
window.contentView!.addSubview(field)
field.setAccessibilityLabel("Catalog")
field.applyMacFont(.systemFont(ofSize: 14))
let english = "Search orders\nSearch"
let german = "Bestellungen und Kunden durchsuchen\nSuchen"

@MainActor func catalogue(_ text: String) {
  field.applyPlaceholder(text, colour: .black)
  installMacHints(field, text)
  field.layoutSubtreeIfNeeded()
}

@MainActor func expect(_ value: String) {
  field.layoutSubtreeIfNeeded()
  let shown = field.placeholderAttributedString?.string ?? field.placeholderString ?? ""
  precondition(shown == value, "expected \(value), saw \(shown)")
}

catalogue(english)
expect("Search orders")
precondition(window.makeFirstResponder(field))
let editor = field.currentEditor() as! NSTextView
let cell = field.cell as! SceneTextFieldCell
cell.edges.left = 80
catalogue(english)
expect("Search")
cell.edges.left = 0
catalogue(english)
expect("Search orders")
field.setFrameSize(NSSize(width: 75, height: 40))
expect("Search")
field.setFrameSize(frame.size)
expect("Search orders")
field.applyMacFont(.systemFont(ofSize: 26))
catalogue(english)
expect("Search")
field.applyMacFont(.systemFont(ofSize: 14))
catalogue(english)
expect("Search orders")
catalogue(german)
expect("Suchen")
catalogue(english)
expect("Search orders")
editor.setMarkedText("かな", selectedRange: NSRange(1..<1), replacementRange: NSRange(0..<0))
let selection = editor.selectedRange()
let mark = editor.markedRange()
catalogue(german)
precondition(field.currentEditor() === editor && editor.hasMarkedText())
precondition(editor.selectedRange() == selection && editor.markedRange() == mark)
precondition(editor.string == "かな" && field.accessibilityLabel() == "Catalog")
editor.insertText("", replacementRange: mark)
precondition(editor.string.isEmpty)
expect("Suchen")
field.applyPlaceholder(english, colour: .black, hint: .systemFont(ofSize: 28))
installMacHints(field, english)
expect("Search")
catalogue("\nSearch")
expect("Search")
catalogue("\n")
expect("")

let search = NSSearchField(frame: frame)
window.contentView!.addSubview(search)
search.font = .systemFont(ofSize: 14)
precondition(window.makeFirstResponder(search))
let searchCell = search.cell as! NSSearchFieldCell
let label = "Orders and customers"
let words = label + "\nSearch"
let width = (label as NSString).size(withAttributes: [.font: search.font!]).width
search.setFrameSize(NSSize(width: width + 10, height: 40))
precondition(searchCell.searchTextRect(forBounds: search.bounds).width < width)
search.applyPlaceholder(words, colour: nil)
installMacHints(search, words)
precondition(search.placeholderAttributedString?.string == "Search")
search.setFrameSize(NSSize(width: width + 100, height: 40))
fitMacHints(search)
precondition(search.placeholderAttributedString?.string == label)
