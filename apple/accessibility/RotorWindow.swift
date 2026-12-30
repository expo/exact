import Foundation

struct RotorWindow {
  struct Match {
    let position: Int
    let top: Double?
    let key: Substring
  }

  let name: String
  let count: Int
  let positions: [Int]
  let matches: [Match]

  init?(_ value: String) {
    var lines = value.split(separator: "\n").makeIterator()
    guard let name = lines.next()?.removingPercentEncoding, let rows = lines.next() else {
      return nil
    }
    let numbers = rows.split(separator: " ").compactMap { Int($0) }
    guard let count = numbers.first else { return nil }
    self.name = name
    self.count = count
    positions = numbers.dropFirst().map { $0 - 1 }
    matches = lines.compactMap { line in
      let parts = line.split(separator: " ", omittingEmptySubsequences: false)
      guard parts.count == 3, let position = Int(parts[0]) else { return nil }
      let top = Double(parts[1])
      guard parts[1] == "-" || top?.isFinite == true else { return nil }
      return Match(position: position, top: top, key: parts[2])
    }
  }

  func sameOrder(as prior: RotorWindow) -> Bool {
    name == prior.name
      && matches.elementsEqual(prior.matches) {
        $0.position == $1.position && $0.key == $1.key
      }
  }
}
