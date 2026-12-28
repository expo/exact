import UIKit

private enum KanaProbe {
  static let token = NSObject()
}

@MainActor func attachRowRecycleChecks(_ host: SessionView) {
  let key = Unmanaged.passUnretained(KanaProbe.token).toOpaque()
  guard objc_getAssociatedObject(host, key) == nil else { return }
  objc_setAssociatedObject(host, key, true, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  Task { @MainActor in
    func named(_ name: String) -> UInt32? {
      host.views.keys.first { host.snapshot?.text($0) == name }
    }
    while named("w-42") == nil { try? await Task.sleep(for: .milliseconds(10)) }
    let id = UInt32(host.snapshot!.parent(named("w-42")!))
    let word = host.views[id]!
    var list = word
    while !(list is UIScrollView) { list = list.superview! }
    func top() -> CGFloat { word.convert(word.bounds, to: list).minY }
    while word.layer.presentation() == nil { try? await Task.sleep(for: .milliseconds(10)) }
    let start = top()
    let button = host.views.values.compactMap { $0 as? UIButton }.first!
    button.sendActions(for: .touchUpInside)
    var intermediate = false
    let deadline = CACurrentMediaTime() + 2
    repeat {
      try? await Task.sleep(for: .milliseconds(10))
      if let live = word.layer.presentation(), top() == 200 {
        let y = top() + live.position.y - word.layer.position.y
        intermediate = intermediate || (y > 41 && y < 199)
        if intermediate && y == 200 { break }
      }
    } while CACurrentMediaTime() < deadline
    let result: [String: Any] = [
      "start": start, "end": top(), "intermediate": intermediate,
      "selected": named("Selected w-42") != nil && host.views[id] === word,
    ]
    let url = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    try! JSONSerialization.data(withJSONObject: result).write(
      to: url.appendingPathComponent("recycle.json"), options: .atomic)
  }
}
