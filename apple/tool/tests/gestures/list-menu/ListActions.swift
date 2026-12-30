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
    guard names == ["Archive", "Delete", "Save", "Details", "Pin"],
      let action = actions.first(where: { $0.name == name }),
      action.actionHandler?(action) == true
    else {
      test.failures.append("\(key) offers \(names), could not run \(name)")
      return
    }
  }
  func answer(_ button: UInt32) {
    NotificationCenter.default.addObserver(
      test, selector: #selector(test.listFocus(_:)),
      name: .init("listFocus"), object: nil)
    if (try? host.dialogues.press(button)) != true {
      test.failures.append("could not answer the alert")
    }
  }
  guard host.window != nil, let saved = id("saved") else { return test.poll() }
  let choices = [("B", "cancel"), ("B", "accept"), ("D", "accept")]
  switch test.step {
  case 0:
    _ = element("D")
    let visits = host.revisionWork["list-action-row"]
    _ = element("B")
    if visits == nil || host.revisionWork["list-action-row"] != visits {
      test.failures.append("reading an unchanged tree revisited the rows")
    }
    tap("mark")
  case 1:
    guard scene.text(saved) == "Archived [*]" else { return test.poll() }
    if host.revisionWork["list-action-row"] != nil {
      test.failures.append("changing an unrelated label revisited the rows")
    }
    invoke("D", "Save")
  case 2:
    guard scene.text(saved) == "Archived [D]" else { return test.poll() }
    invoke("B", "Archive")
  case 3:
    guard scene.text(saved) == "Archived [A,B,C]" else { return test.poll() }
    invoke("B", "Pin")
  case 4:
    guard scene.text(saved) == "Archived [B]" else { return test.poll() }
    tap("clear")
    test.waitingFor = scene.header.revision
  case 5, 7, 9:
    let index = (test.step - 5) / 2
    guard test.records.count == index else { return test.poll() }
    if index == 0 {
      let cover = ListActionCover()
      cover.modalPresentationStyle = .overFullScreen
      host.dialogues.owner()?.present(cover, animated: false)
      cover.hold = true
    }
    invoke(choices[index].0, "Delete")
  case 6, 8, 10:
    let index = (test.step - 6) / 2
    if let cover = host.dialogues.owner() as? ListActionCover, cover.hold {
      guard host.postedRuns == 0 else { return test.poll() }
      if !host.dialogues.presented.isEmpty { test.failures.append("presented during a transition") }
      cover.hold = false
      host.dialogues.retryPendingShows()
      return test.poll()
    }
    let (key, response) = choices[index]
    guard let dialog = id("confirm"),
      let alert = host.dialogues.controllers[dialog] as? UIAlertController,
      !alert.isBeingPresented, alert.view.window != nil, let button = id(response)
    else { return test.poll() }
    if host.dialogues.presented.count != 1 || alert.title != "Delete \(key)?"
      || alert.message != "Request \(index + 1)"
    {
      test.failures.append("unexpected alert \(alert.title ?? "") / \(alert.message ?? "")")
    }
    answer(button)
  case 11:
    guard test.records.count == 3 else { return test.poll() }
    invoke("C", "Details")
  case 12:
    guard let dialog = id("info"),
      let alert = host.dialogues.controllers[dialog] as? UIAlertController,
      !alert.isBeingPresented, alert.view.window != nil, let button = id("done")
    else { return test.poll() }
    answer(button)
  case 13:
    guard test.records.count == 4 else { return test.poll() }
    tap("conceal")
    test.waitingFor = scene.header.revision
  case 14:
    if element("C")?.accessibilityCustomActions?.isEmpty == false { test.failures.append("hidden") }
    tap("conceal")
    test.waitingFor = scene.header.revision
  case 15:
    if element("C")?.accessibilityCustomActions?.count != 5 { test.failures.append("unhidden") }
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

// Hold the presenter until the command's revision has been acknowledged.
@MainActor private final class ListActionCover: UIViewController {
  var hold = false
  override var isBeingPresented: Bool { hold || super.isBeingPresented }
}
