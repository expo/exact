import UIKit

@MainActor
final class FieldSuggestions: UITableView, UITableViewDelegate, UITableViewDataSource {
  static let key = unsafeBitCast(FieldSuggestions.self, to: UnsafeRawPointer.self)
  weak var field: UITextField?
  weak var host: SessionView?
  private weak var owner: UIViewController?
  private var commands = [UIKeyCommand]()
  private var rows = [FieldSuggestion]()
  private var draft = ""
  private var dismissed: String?

  func close() {
    for command in commands { owner?.removeKeyCommand(command) }
    commands = []
    removeFromSuperview()
    rows = []
  }

  func refresh() {
    guard let field, let window = field.window, field.isFirstResponder,
      field.markedTextRange == nil, let host, host.textInputPermitsEdit(field),
      let scene = host.snapshot
    else { return close() }
    let text = field.text ?? ""
    if dismissed == text { return }
    dismissed = nil
    let next = scene.choices(for: UInt32(clamping: field.tag), draft: text)
    guard !next.isEmpty else { return close() }
    if next != rows || text != draft || self.window !== window {
      close()
      rows = next
      draft = text
      rowHeight = 56
      dataSource = self
      delegate = self
      layer.cornerRadius = 10
      reloadData()
      window.addSubview(self)
      translatesAutoresizingMaskIntoConstraints = false
      let guide = window.safeAreaLayoutGuide
      let height = heightAnchor.constraint(equalToConstant: CGFloat(min(4, rows.count)) * rowHeight)
      height.priority = .defaultHigh
      let below = field.convert(field.bounds, to: window).midY < window.bounds.midY
      NSLayoutConstraint.activate([
        leadingAnchor.constraint(equalTo: field.leadingAnchor),
        trailingAnchor.constraint(equalTo: field.trailingAnchor), height,
        topAnchor.constraint(greaterThanOrEqualTo: guide.topAnchor),
        bottomAnchor.constraint(lessThanOrEqualTo: window.keyboardLayoutGuide.topAnchor),
        below
          ? topAnchor.constraint(equalTo: field.bottomAnchor)
          : bottomAnchor.constraint(equalTo: field.topAnchor),
      ])
      owner =
        sequence(first: field as UIResponder, next: { $0.next }).compactMap {
          $0 as? UIViewController
        }.first
      for input in [
        UIKeyCommand.inputDownArrow, UIKeyCommand.inputUpArrow, UIKeyCommand.inputEscape,
      ] {
        install(input)
      }
    }
  }

  private func install(_ input: String) {
    let command = UIKeyCommand(
      input: input, modifierFlags: [], action: #selector(UITextField.chooseSuggestion))
    command.wantsPriorityOverSystemBehavior = true
    owner?.addKeyCommand(command)
    commands.append(command)
  }

  func handle(_ input: String) {
    guard field?.markedTextRange == nil, !rows.isEmpty else { return }
    if input == UIKeyCommand.inputEscape {
      dismissed = draft
      return close()
    }
    if input == "\r" {
      if let path = indexPathForSelectedRow { complete(path) }
      return
    }
    let down = input == UIKeyCommand.inputDownArrow
    let current = indexPathForSelectedRow?.row
    if current == nil { install("\r") }
    let row = down ? min(rows.count - 1, (current ?? -1) + 1) : max(0, (current ?? rows.count) - 1)
    selectRow(at: IndexPath(row: row, section: 0), animated: false, scrollPosition: .middle)
  }

  func tableView(_ table: UITableView, numberOfRowsInSection section: Int) -> Int { rows.count }

  func tableView(_ table: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
    let row = rows[path.row]
    let cell =
      table.dequeueReusableCell(withIdentifier: "choice")
      ?? UITableViewCell(style: .subtitle, reuseIdentifier: "choice")
    cell.textLabel?.text = row.label
    cell.detailTextLabel?.text = row.subtitle
    return cell
  }

  func tableView(_ table: UITableView, didSelectRowAt path: IndexPath) { complete(path) }

  private func complete(_ path: IndexPath) {
    defer { close() }
    guard rows.indices.contains(path.row), let field, field.isFirstResponder,
      field.markedTextRange == nil, (field.text ?? "") == draft, let host,
      host.snapshot?.choices(for: UInt32(clamping: field.tag), draft: draft) == rows
    else { return }
    let value = rows[path.row].value
    let range = NSRange(location: 0, length: draft.utf16.count)
    guard host.textInputPermitsEdit(field, replacing: (range, value)) else { return }
    dismissed = value
    field.text = value
    host.edit(field)
  }
}

extension UITextField {
  fileprivate var suggestionsTable: FieldSuggestions? {
    objc_getAssociatedObject(self, FieldSuggestions.key) as? FieldSuggestions
  }
  @objc fileprivate func chooseSuggestion(_ command: UIKeyCommand) {
    if let input = command.input { suggestionsTable?.handle(input) }
  }
}

@MainActor func watchSuggestions(_ host: SessionView, _ field: UITextField) {
  field.addTarget(
    host, action: #selector(SessionView.showChoices), for: [.editingDidBegin, .editingChanged])
  field.addTarget(host, action: #selector(SessionView.endChoices), for: .editingDidEnd)
}

extension SessionView {
  @objc fileprivate func showChoices(_ field: UITextField) {
    guard let scene = snapshot, !suggestion(scene, UInt32(clamping: field.tag)).isEmpty else {
      return
    }
    let table = field.suggestionsTable ?? FieldSuggestions()
    table.field = field
    table.host = self
    objc_setAssociatedObject(field, FieldSuggestions.key, table, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    objc_setAssociatedObject(self, FieldSuggestions.key, table, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    table.refresh()
  }

  @objc fileprivate func endChoices(_ field: UITextField) {
    if let table = field.suggestionsTable {
      table.close()
      if objc_getAssociatedObject(self, FieldSuggestions.key) as? FieldSuggestions === table {
        objc_setAssociatedObject(
          self, FieldSuggestions.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      }
    }
    objc_setAssociatedObject(field, FieldSuggestions.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
}

@MainActor func refreshSuggestions(_ host: SessionView) {
  (objc_getAssociatedObject(host, FieldSuggestions.key) as? FieldSuggestions)?.refresh()
}
