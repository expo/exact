@MainActor func checkRepeatedEntries(
  _ host: SessionView, _ id: UInt32, change: (String) -> Void
) {
  let results = MotionResults.of(host)
  var answers: [String] = []
  func follow(_ label: String) {
    results.follow(id) { _, finished in
      answers.append(finished ? label : "cancelled " + label)
      return true
    }
    CATransaction.flush()
  }
  func expect(_ expected: [String]) {
    let limit = Date().addingTimeInterval(3)
    while answers.count < expected.count && Date() < limit {
      _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02))
    }
    guard answers == expected else { fatalError("expected \(expected), got \(answers)") }
  }

  change("single")
  follow("original")
  let start = CACurrentMediaTime()
  change("pair")
  follow("added")
  expect(["added"])
  guard CACurrentMediaTime() - start >= 0.2 else {
    fatalError("answered before the new entry ended")
  }
  change("short")
  guard results.groups[id] == nil else { fatalError("retiming started another motion") }
  expect(["added", "original"])

  change("none")
  change("pair")
  follow("both")
  change("short")
  expect(["added", "original", "cancelled both"])
  change("none")
  change("short")
  follow("last")
  change("longFirst")
  expect(["added", "original", "cancelled both", "last"])

  change("single")
  guard results.groups[id] == nil else { fatalError("lengthening started a second wait") }
  for name in ["delay", "unfilled"] {
    answers.removeAll()
    change("none")
    change("single")
    follow(name)
    let began = CACurrentMediaTime()
    change(name)
    guard results.groups[id] == nil else { fatalError("new wait for " + name) }
    expect([name])
    guard CACurrentMediaTime() - began >= 0.15 else { fatalError("early answer for " + name) }
  }
}
