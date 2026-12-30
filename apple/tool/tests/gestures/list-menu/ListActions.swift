import UIKit

extension UIAccessibility {
  @MainActor static func post(notification: UIAccessibility.Notification, argument: NSObject) {
    if notification == .layoutChanged {
      NotificationCenter.default.post(name: .init("listFocus"), object: argument)
    }
    UIAccessibility.post(notification: notification, argument: argument as Any)
  }
}

@MainActor func checkListActions(
  _ test: AccessibilityChecks, _ host: SessionView, _ scene: Snapshot
) {
  func id(_ name: String) -> UInt32? { scene.all.first { host.testIdentifier($0) == name } }
  func element(_ key: String) -> NSObject? {
    guard let node = id("label-\(key)") else { return nil }
    _ = host.accessibleTree(nil)
    return host.views[node] ?? host.accessObjects[node]?.1
  }
  func tap(_ name: String) {
    (id(name).flatMap { host.views[$0] } as? UIControl)?.sendActions(for: .touchUpInside)
  }
  func invoke(_ key: String, _ name: String) {
    let actions = element(key)?.accessibilityCustomActions ?? []
    let names = actions.map(\.name)
    guard names == ["Archive", "Delete", "Save"],
      let action = actions.first(where: { $0.name == name }),
      action.actionHandler?(action) == true
    else {
      test.failures.append("\(key) offers \(names), could not run \(name)")
      return
    }
  }
  guard host.window != nil, let saved = id("saved") else { return test.poll() }
  let choices = [("B", "cancel"), ("B", "accept"), ("D", "accept")]
  switch test.step {
  case 0:
    invoke("D", "Save")
  case 1:
    guard scene.text(saved) == "Archived [D]" else { return test.poll() }
    invoke("B", "Archive")
  case 2:
    guard scene.text(saved) == "Archived [A,B,C]" else { return test.poll() }
    tap("clear")
    test.waitingFor = scene.header.revision
  case 3, 5, 7:
    let index = (test.step - 3) / 2
    guard test.records.count == index else { return test.poll() }
    invoke(choices[index].0, "Delete")
  case 4, 6, 8:
    let index = (test.step - 4) / 2
    let (key, answer) = choices[index]
    guard let dialog = id("confirm"),
      let alert = host.dialogues.controllers[dialog] as? UIAlertController,
      !alert.isBeingPresented, alert.view.window != nil, let button = id(answer)
    else { return test.poll() }
    if host.dialogues.presented.count != 1 || alert.title != "Delete \(key)?"
      || alert.message != "Request \(index + 1)"
    {
      test.failures.append("unexpected alert \(alert.title ?? "") / \(alert.message ?? "")")
    }
    NotificationCenter.default.addObserver(
      test, selector: #selector(test.listFocus(_:)),
      name: .init("listFocus"), object: nil)
    if (try? host.dialogues.press(button)) != true {
      test.failures.append("could not press \(answer)")
    }
  case 9:
    guard test.records.count == 3 else { return test.poll() }
    tap("lock")
    test.waitingFor = scene.header.revision
  default:
    if element("C")?.accessibilityCustomActions?.isEmpty == false { test.failures.append("locked") }
    return test.finish()
  }
  if !test.failures.isEmpty { return test.finish() }
  test.step += 1
  test.poll()
}

extension AccessibilityChecks {
  @objc func listFocus(_ note: Notification) {
    NotificationCenter.default.removeObserver(self, name: note.name, object: nil)
    records.append(["focus": (note.object as? NSObject)?.accessibilityLabel ?? ""])
  }
}
