import AppKit

let macosHasMultiWindow = true
let macCoreOffMain = false

extension ExactWindow {
  static let openingRect = windowFrame
  convenience init(title: String, contentRect: NSRect, style: StyleMask, named: Bool) {
    self.init(contentRect: contentRect, styleMask: style, backing: .buffered, defer: true)
  }
}

extension SessionView {
  func sessionError() -> String { refusal }
}

func exact_account_view_waiting_for_login(_ raw: Raw) -> Bool { Int(bitPattern: raw) <= 2 }
func exact_account_view_export_nav(_ raw: Raw, _ length: inout Int) -> Bytes? { nil }
func exact_account_view_restore_nav(_ raw: Raw, _ start: Bytes?, _ count: Int) -> Bool {
  MainActor.assumeIsolated {
    let app = NSApp.delegate as! ExactMacAppDelegate
    app.restored[Int(bitPattern: raw)] = Data(bytes: start!, count: count)
  }
  return true
}

extension ExactMacAppDelegate {
  var planData: Data { Data() }
  var defaultStartURL: String { "/" }
  var appHandle: OpaquePointer? { nil }
  enum Presentation { case restore, auxiliariesOnly }
  func startIfNeeded(presentation: Presentation) { precondition(presentation == .auxiliariesOnly) }

  func restore(_ registry: MacWindowRegistry) {
    let records = [Data("A".utf8), Data("B".utf8)]
    for id in records.indices.reversed() {
      let archive = NSKeyedArchiver(requiringSecureCoding: true)
      archive.encode(records[id], forKey: MacWindowRecord.field)
      let coder = try! NSKeyedUnarchiver(forReadingFrom: archive.encodedData)
      MacWindowRecord.restoreWindow(withIdentifier: .init("exact.blank.\(id)"), state: coder) {
        window, error in precondition(error == nil && window != nil)
      }
    }
    finishMacRestoration(self)
    guard registry.windows.count == 2 else { exit(6) }
    guard let shared = registry.page(2).originStartupStorage as? MacAccountWindows,
      registry.page(3).originStartupStorage === shared, let host = shared.host
    else { exit(8) }

    func pump(_ mounts: [UInt64: UInt64]) {
      Origin.mounts = mounts
      _ = host.entries.pump(Raw(bitPattern: 9)!)
    }
    pump([2: 1, 3: 2])
    guard restored.isEmpty else { exit(7) }
    pump([:])
    pump([2: 3, 3: 4])
    guard restored == [3: records[1], 4: records[0]] else { exit(9) }
    pump([2: 5, 3: 6])
    guard restored.count == 2 else { exit(10) }
  }
}
