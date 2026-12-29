import UIKit
import WebKit

@main struct Insets {
  @MainActor static func main() {
    let window = UIWindow(frame: UIScreen.main.bounds)
    let root = UIViewController()
    window.rootViewController = root
    window.makeKeyAndVisible()
    root.additionalSafeAreaInsets.bottom = 34 - root.view.safeAreaInsets.bottom
    let reader = ExactWebViewReader(frame: root.view.bounds)
    root.view.addSubview(reader)
    let html = """
      <meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
      <style>body{margin:0}</style>
      <div id="small" style="height:100svh"></div><div id="large" style="height:100lvh"></div>
      """
    var loads = 0
    reader.covered.bottom = 80
    // A right inset changes the layout width only when WebKit sees the obstruction.
    reader.covered.right = 40
    reader.present(
      session: 1, node: 1, generation: 1, document: 1,
      source: "data:text/html," + html, width: Float(reader.bounds.width),
      policy: { true }, resized: { _, _ in true },
      loaded: {
        loads += 1
        return true
      }, csp: "script-src 'none'",
      rules: #"[{"trigger":{"url-filter":".*"},"action":{"type":"block"}}]"#)
    func wait(_ ready: () -> Bool, line: UInt = #line) {
      let end = Date(timeIntervalSinceNow: 10)
      while !ready() {
        precondition(Date() < end, "Timed out at line \(line)")
        RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
      }
    }
    wait { loads == 1 }
    let web = reader.content!
    let scroll = web.scrollView
    precondition(scroll.contentInsetAdjustmentBehavior == .never)
    func bar(_ height: CGFloat) {
      reader.covered.bottom = height
      web.layoutIfNeeded()
      precondition(scroll.adjustedContentInset.bottom == height)
    }
    for height: CGFloat in [34, 80, 34] {
      bar(height)
      precondition(web.minimumViewportInset.bottom == 34 && web.maximumViewportInset.bottom == 80)
      let expected = [Int(web.bounds.height) - 80, Int(web.bounds.height) - 34]
      var measured: [Int]?
      web.callAsyncJavaScript(
        "await new Promise(requestAnimationFrame); return [small.offsetHeight, large.offsetHeight]",
        arguments: [:], in: nil, in: .defaultClient
      ) { result in
        measured = try? result.get() as? [Int]
      }
      wait { measured != nil }
      precondition(measured == expected, "viewport heights \(String(describing: measured))")
    }
    reader.covered.right = 0
    bar(0)
    precondition(web.minimumViewportInset == .zero && web.maximumViewportInset == .zero)
    bar(80)
    precondition(web.minimumViewportInset.bottom == 0 && web.maximumViewportInset.bottom == 80)
    bar(34)
    reader.frame.size.width -= 10
    reader.layoutIfNeeded()
    precondition(web.maximumViewportInset.bottom == 34)
    bar(80)
    scroll.contentInsetAdjustmentBehavior = .always
    web.setNeedsLayout()
    web.layoutIfNeeded()
    precondition(web.minimumViewportInset.top == web.safeAreaInsets.top)
    precondition(scroll.adjustedContentInset.bottom == 80)
    precondition(scroll.verticalScrollIndicatorInsets.bottom == 46)
    precondition(scroll.horizontalScrollIndicatorInsets.bottom == 46)
    bar(34)
    precondition(scroll.verticalScrollIndicatorInsets == .zero)
    precondition(scroll.horizontalScrollIndicatorInsets == .zero)
    precondition(loads == 1)
    print("passed")
  }
}
