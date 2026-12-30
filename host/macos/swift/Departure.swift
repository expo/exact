import AppKit

@MainActor final class MacDeparture {
  let ticket: UInt64
  let alert: NSAlert

  init(_ ticket: UInt64) {
    self.ticket = ticket
    alert = draftAlert(closing: false, save: macDepartureCanSave)
  }

  static func sync(_ host: SessionView) {
    guard !host.retired, let window = host.window, let session = host.session else { return }
    let ticket = departureTicket(session)
    if let previous = host.editorData.departure {
      guard previous.ticket != ticket else { return }
      host.editorData.departure = nil
      if previous.alert.window.sheetParent === window {
        window.endSheet(previous.alert.window)
      }
    }
    guard ticket != 0 else { return }
    restoreDraftSelection(host)
    let question = MacDeparture(ticket)
    host.editorData.departure = question
    question.alert.beginSheetModal(for: window) { [weak host, weak question] response in
      guard let host, let question, host.editorData.departure === question, !host.retired,
        host.session == session, departureTicket(session) == ticket
      else { return }
      func finish(discard: Bool = false, saved: Bool = false) {
        guard !host.retired, host.session == session, host.editorData.departure === question else {
          return
        }
        if !answerDeparture(session, ticket, discard, saved) {
          host.editorData.departure = nil
          host.presentRefusal(host.sessionError())
        }
        host.take()
      }
      if macDepartureCanSave && response == .alertFirstButtonReturn {
        saveBeforeLeaving(host) { finish(saved: $0) }
      } else {
        finish(
          discard: response
            == (macDepartureCanSave ? .alertThirdButtonReturn : .alertSecondButtonReturn))
      }
    }
  }
}
