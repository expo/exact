// The part of a session that SheetStops.swift reads, and a sheet to apply it to.
import UIKit

typealias Stop = UISheetPresentationController.Detent
enum Side { case chrome }
struct ExactSceneEntry { let route: UInt32 = 1, visit: UInt64 = 1, node: UInt32 = 1 }
struct ExactSceneChrome { var sheet_stops: UInt32 = 0, sheet_grabber: UInt32 = 0 }
struct Snapshot {
  var chrome = ExactSceneChrome()
  func row(_: UInt32, _: Side) -> ExactSceneChrome? { chrome }
}
let peek = Stop.Identifier("peek")
final class SessionView {
  var snapshot: Snapshot? = Snapshot()
  func declaredRouteDetents(_: UInt32, visit _: UInt64) -> [Stop]? {
    [.custom(identifier: peek) { _ in 120 }, .medium(), .large()]
  }
}
func sheetStopIds(_: SessionView, _: ExactSceneEntry) -> [Stop.Identifier]? {
  [peek, .medium, .large]
}

@main final class AppDelegate: UIResponder, UIApplicationDelegate {}
final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?
  let session = SessionView()
  var failures: [String] = []

  func scene(
    _ scene: UIScene, willConnectTo _: UISceneSession, options _: UIScene.ConnectionOptions
  ) {
    let window = UIWindow(windowScene: scene as! UIWindowScene)
    window.rootViewController = UIViewController()
    window.makeKeyAndVisible()
    self.window = window
    Task { @MainActor in
      await run()
      let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      let report = try! JSONSerialization.data(withJSONObject: ["failures": failures])
      try! report.write(to: folder.appendingPathComponent("modal-sheet-bounds.json"))
    }
  }

  /// The height of the sheet once it has kept it for ten frames.
  @MainActor func height(_ page: UIViewController) async -> CGFloat {
    var last = CGFloat.nan
    var kept = 0
    for _ in 0..<600 where kept < 10 {
      try? await Task.sleep(nanoseconds: 16_000_000)
      let frame = page.view.layer.presentation()?.convert(page.view.bounds, to: nil) ?? .zero
      let shown = window!.bounds.height - frame.minY
      kept = shown == last ? kept + 1 : 0
      last = shown
    }
    return last
  }

  @MainActor func run() async {
    let root = window!.rootViewController!
    let page = UIViewController()
    let sheet = page.sheetPresentationController!
    sheet.detents = session.declaredRouteDetents(1, visit: 1)!
    sheet.largestUndimmedDetentIdentifier = peek
    await withCheckedContinuation { done in
      root.present(page, animated: false) { done.resume() }
    }
    func offer(_ stops: UInt32) async -> CGFloat {
      session.snapshot!.chrome.sheet_stops = stops
      sheet.animateChanges {
        sheet.largestUndimmedDetentIdentifier = peek
        limitSheetStops(session, ExactSceneEntry(), sheet)
      }
      return await height(page)
    }
    func select(_ stop: Stop.Identifier) async -> CGFloat {
      sheet.animateChanges { sheet.selectedDetentIdentifier = stop }
      return await height(page)
    }
    func reachesRoot() -> Bool {
      let hit = window!.hitTest(CGPoint(x: window!.bounds.midX, y: 60), with: nil)
      return hit?.isDescendant(of: root.view) == true
    }
    func check(_ holds: Bool, _ name: String) { if !holds { failures.append(name) } }

    let low = await height(page)
    check(reachesRoot(), "the lowest stop covers the page behind")
    let medium = await offer(0b110)
    check(medium > low + 100, "a sheet at a removed stop did not move up")
    check(!reachesRoot(), "the page behind takes touches without its stop")
    check(sheet.largestUndimmedDetentIdentifier == nil, "a removed stop stays the undimmed limit")
    check(await offer(0) == medium, "the sheet left its stop when another came back")
    check(!reachesRoot(), "the page behind takes touches at Medium")
    check(await select(peek) == low, "the stop that came back is not offered")
    check(reachesRoot(), "the page behind takes no touches at the stop that came back")
    let large = await select(.large)
    check(await offer(0b110) == large, "a sheet at a stop that is left moved")
    check(await offer(0b001) == low, "a sheet above every stop did not move to the tallest")
    check(!sheet.prefersGrabberVisible, "a sheet with one stop shows a handle")
  }
}
