#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

/// What a root tab's bar item takes from its authored tab: a text tab's title,
/// an image-only tab named by `aria-label` (no title drawn, the name spoken),
/// and a bundled raster that keeps its own colours under `multicolor`.
final class TabFaceItemsIOSTests: XCTestCase {
    private var window: UIWindow?
    private var sessions: [ExactSession] = []
    private var previousAssets: URL?

    override func setUp() {
        super.setUp()
        UIView.setAnimationsEnabled(false)
        previousAssets = ExactApp.shared.assetRoot
    }

    override func tearDown() {
        for session in sessions { session.destroy() }
        sessions = []
        if let previousAssets { ExactApp.shared.assetRoot = previousAssets }
        previousAssets = nil
        window?.isHidden = true
        window = nil
        UIView.setAnimationsEnabled(true)
        super.tearDown()
    }

    private func fixture() throws -> ExactSession {
        let env = ProcessInfo.processInfo.environment
        let plan = try Data(contentsOf: URL(fileURLWithPath: try XCTUnwrap(env["EXACT_TAB_FACES_PLAN"],
                                                                          "build.mjs --test --ios compiles EXACT_TAB_FACES_PLAN")))
        // The raster the third tab draws, at a root the session's resolver reads.
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root.appendingPathComponent("assets"), withIntermediateDirectories: true)
        try XCTUnwrap(png()).write(to: root.appendingPathComponent("assets/tab-icon.png"))
        ExactApp.shared.assetRoot = root
        let session = ExactApp.shared.makeSession(label: "tab-face-items")
        sessions.append(session)
        let view = ExactView(session: session)
        let host = UIViewController()
        let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
        let window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: CGRect(x: 0, y: 0, width: 402, height: 874))
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(view)
        self.window = window
        XCTAssertNil(session.boot(plan: plan, size: window.frame.size).error)
        view.frame = host.view.bounds
        view.layoutIfNeeded()
        waitFor("root tab container and selected stack are ready") {
            let navigation = session.presenter.navigationHost
            return navigation.tabController?.viewIfLoaded?.window != nil
                && navigation.tabController?.selectedViewController?.viewIfLoaded?.window != nil
        }
        return session
    }

    private func png() -> Data? {
        let format = UIGraphicsImageRendererFormat.default()
        format.scale = 1
        let image = UIGraphicsImageRenderer(size: CGSize(width: 2, height: 2), format: format).image { context in
            UIColor.red.setFill()
            context.fill(CGRect(x: 0, y: 0, width: 1, height: 2))
            UIColor.blue.setFill()
            context.fill(CGRect(x: 1, y: 0, width: 1, height: 2))
        }
        return image.pngData()
    }

    private func items(_ session: ExactSession) throws -> [UITabBarItem] {
        let tabs = try XCTUnwrap(session.presenter.navigationHost.tabController)
        return try (0..<3).map { try XCTUnwrap(tabs.tabControllers?[$0].tabBarItem) }
    }

    func testATextTabKeepsItsTitleAndAnImageOnlyTabDrawsNone() throws {
        let session = try fixture()
        let items = try items(session)
        XCTAssertEqual(items[0].title, "Home", "a tab with text keeps it under the glyph")
        XCTAssertTrue(items[1].title?.isEmpty ?? true, "an image-only tab draws no title, centred")
        XCTAssertEqual(items[1].accessibilityLabel, "Agent", "and speaks the name aria-label gives it")
        XCTAssertNotNil(items[1].image)
        XCTAssertTrue(items[2].title?.isEmpty ?? true)
        XCTAssertEqual(items[2].accessibilityLabel, "Photo")
    }

    func testAMulticolorRasterKeepsItsColoursAndASymbolTakesTheTint() throws {
        let session = try fixture()
        let items = try items(session)
        XCTAssertEqual(items[2].image?.renderingMode, .alwaysOriginal, "the raster keeps its own colours")
        XCTAssertNotEqual(items[1].image?.renderingMode, .alwaysOriginal, "a symbol still takes the bar's tint")
    }
}

#endif
