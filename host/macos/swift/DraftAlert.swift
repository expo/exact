import AppKit

@MainActor func draftAlert(closing: Bool, save: Bool) -> NSAlert {
  let alert = NSAlert()
  if save {
    alert.messageText = closing ? "Save changes before closing?" : "Save changes before leaving?"
    alert.informativeText = "Discarding will remove the unsaved changes in this window."
    alert.addButton(withTitle: "Save")
  } else {
    alert.messageText = "Discard unsaved changes?"
    alert.informativeText =
      closing
      ? "To keep your edits, cancel and save before closing this window."
      : "Your edits to this draft will be lost."
  }
  let cancel = alert.addButton(withTitle: closing ? "Cancel" : "Keep Editing")
  if save || !closing { cancel.keyEquivalent = "\u{1b}" }
  alert.addButton(withTitle: "Discard").hasDestructiveAction = true
  return alert
}
