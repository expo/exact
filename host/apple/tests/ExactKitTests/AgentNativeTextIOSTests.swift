#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNativeViews

final class AgentNativeTextIOSTests: XCTestCase {
    private var session: ExactSession!
    private var window: UIWindow!
    private var owner: NodeView!
    private var editor: ProbeEditor!

    override func setUpWithError() throws {
        try super.setUpWithError()
        TextProbe.table.withUnsafeBytes { NativeViews.install(table: $0.baseAddress!) }
        session = ExactApp.shared.makeSession(label: "native-text")
        let p = session.presenter
        let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
        window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        window.rootViewController = UIViewController()
        window.makeKeyAndVisible()
        window.rootViewController!.view.addSubview(p.viewport)
        p.viewport.frame = window.bounds
        try XCTUnwrap(session.nativeViews).install(module: UnsafeMutableRawPointer(bitPattern: 1)!)
        owner = NodeView(id: 10, kind: "native", presenter: p)
        owner.frame = CGRect(x: 12, y: 80, width: 290, height: 52)
        p.viewport.addSubview(owner)
        p.views[10] = owner
        session.natives.create(owner: owner)
        owner.props = ["nativeViewModuleName": "probe-editor", "nativeViewProps": "{}"]
        session.natives.update(owner)
        window.layoutIfNeeded()
        editor = try XCTUnwrap(TextProbe.mounted)
    }

    override func tearDown() {
        editor?.onFocus = nil
        session?.natives.destroy(id: 10)
        session?.destroy()
        session = nil
        owner = nil
        editor = nil
        window?.isHidden = true
        window = nil
        NativeViews.uninstallTable()
        super.tearDown()
    }

    private func type(_ text: String) -> [String: Any] {
        Agent(session: session).type(["id": 10, "text": text])
    }

    func testTypingFocusesTheModulesOwnEditorAndDeliversTextOnce() {
        let text = "Café ☕️\n@src/App"
        let reply = type(text)
        XCTAssertEqual(reply["delivery"] as? String, "native-module", "\(reply)")
        XCTAssertEqual(reply["typed"] as? Int, 10)
        XCTAssertTrue(editor.isFirstResponder)
        XCTAssertEqual(editor.received, [text])
        XCTAssertNil(type("")["error"])
        XCTAssertEqual(editor.received, [text, ""])
    }

    func testUnreachableAndReadOnlyEditorsRefuseInput() {
        for key in ["disabled", "inert", "editable"] {
            owner.props[key] = key == "editable" ? "false" : "true"
            XCTAssertNotNil(type(key)["error"])
            owner.props[key] = nil
        }
        owner.isHidden = true
        XCTAssertNotNil(type("hidden owner")["error"])
        owner.isHidden = false
        editor.isHidden = true
        XCTAssertNotNil(type("hidden field")["error"])
        editor.isHidden = false
        editor.isEnabled = false
        XCTAssertNotNil(type("disabled field")["error"])
        editor.isEnabled = true
        editor.removeFromSuperview()
        window.rootViewController!.view.addSubview(editor)
        XCTAssertNotNil(type("outside the module")["error"])
        XCTAssertTrue(editor.received.isEmpty)
    }

    func testChangingEditabilityDuringFocusRefusesDelivery() {
        editor.onFocus = { [weak self] in self?.owner.props["editable"] = "false" }
        XCTAssertNotNil(type("stale")["error"])
        XCTAssertEqual(owner.props["editable"], "false")
        XCTAssertTrue(editor.received.isEmpty)
    }

    func testRedirectingFocusDoesNotRetargetTheRequest() throws {
        let root = try XCTUnwrap(editor.superview as? ProbeRoot)
        let other = ProbeEditor(frame: editor.frame)
        editor.onFocus = { [weak root] in root?.insertSubview(other, at: 0) }
        XCTAssertNotNil(type("stale")["error"])
        XCTAssertTrue(root.subviews.first === other)
        XCTAssertEqual(root.attempts, 0)
    }

    func testLosingInteractionDuringFocusPreventsInput() throws {
        let root = try XCTUnwrap(editor.superview as? ProbeRoot)
        editor.onFocus = { [weak root] in root?.isUserInteractionEnabled = false }
        XCTAssertNotNil(type("disabled")["error"])
        XCTAssertFalse(root.isUserInteractionEnabled)
        XCTAssertEqual(root.attempts, 0)
    }

    func testASelectableReadOnlyTextViewDoesNotTakeFocusOrInput() throws {
        let root = try XCTUnwrap(editor.superview as? ProbeRoot)
        let text = UITextView(frame: editor.frame)
        text.isSelectable = true
        text.isEditable = false
        root.insertSubview(text, at: 0)
        XCTAssertNotNil(type("read only")["error"])
        XCTAssertFalse(text.isFirstResponder)
        XCTAssertEqual(root.attempts, 0)
    }

    func testMissingHooksRefuseBeforeFocus() {
        for offset in [64, 112] {
            var bytes = TextProbe.table
            bytes.replaceSubrange(offset..<(offset + 8), with: [UInt8](repeating: 0, count: 8))
            bytes.withUnsafeBytes { NativeViews.install(table: $0.baseAddress!) }
            XCTAssertNotNil(type("unavailable")["error"])
            XCTAssertFalse(editor.isFirstResponder)
            XCTAssertTrue(editor.received.isEmpty)
        }
    }

    func testAModuleRefusalDoesNotFallBackToTypingInTheField() throws {
        let root = try XCTUnwrap(editor.superview as? ProbeRoot)
        root.reject = true
        let result = type("refused")
        XCTAssertEqual(result["error"] as? String, "native view refused agent input")
        XCTAssertNil(result["typed"])
        XCTAssertEqual(root.attempts, 1)
        XCTAssertTrue(editor.received.isEmpty)
        XCTAssertTrue(editor.text?.isEmpty != false)
    }

    func testReplacingAModuleDuringFocusDoesNotDeliverToEitherEditor() throws {
        editor.onFocus = { [unowned self] in
            session.natives.destroy(id: 10)
            session.natives.create(owner: owner)
            session.natives.update(owner)
        }
        XCTAssertNotNil(type("stale")["error"])
        let replacement = try XCTUnwrap(TextProbe.mounted)
        XCTAssertFalse(editor === replacement)
        XCTAssertTrue(editor.received.isEmpty)
        XCTAssertTrue(replacement.received.isEmpty)
    }
}

private final class ProbeRoot: UIView {
    var attempts = 0
    var reject = false
}

private final class ProbeEditor: UITextField {
    var received: [String] = []
    var onFocus: (() -> Void)?
    override func becomeFirstResponder() -> Bool {
        let didFocus = super.becomeFirstResponder()
        if didFocus { onFocus?() }
        return didFocus
    }
}

private enum TextProbe {
    nonisolated(unsafe) static weak var mounted: ProbeEditor?
    private static let roster = strdup(#"{"probe-editor":{"snapshot":false}}"#)!
    static let table: [UInt8] = {
        var bytes = [UInt8](repeating: 0, count: 120)
        func put<T>(_ value: T, _ offset: Int) {
            withUnsafeBytes(of: value) { for (i, byte) in $0.enumerated() { bytes[offset + i] = byte } }
        }
        let create: NativeTable.CreateFn = { _, _, _, _, _, _, _, _, _, _, _ in
            let root = ProbeRoot()
            let editor = ProbeEditor(frame: CGRect(x: 0, y: 0, width: 290, height: 52))
            mounted = editor
            root.addSubview(editor)
            return Unmanaged.passRetained(root).toOpaque()
        }
        let view: NativeTable.ViewFn = { $0 }
        let focus: NativeTable.ViewFn = { raw in
            let root = Unmanaged<UIView>.fromOpaque(raw!).takeUnretainedValue()
            return root.subviews.first.map { Unmanaged.passUnretained($0).toOpaque() }
        }
        let set: NativeTable.SetFn = { _, _, _, _, _ in 0 }
        let input: NativeTable.SetFn = { raw, json, length, _, _ in
            let root = Unmanaged<ProbeRoot>.fromOpaque(raw!).takeUnretainedValue()
            root.attempts += 1
            guard !root.reject, let field = root.subviews.first as? ProbeEditor, field.isFirstResponder,
                  let json, let values = try? JSONDecoder().decode([String: String].self, from: Data(bytes: json, count: Int(length))),
                  let text = values["text"] else { return 1 }
            field.received.append(text)
            return 0
        }
        let destroy: NativeTable.DestroyFn = { Unmanaged<UIView>.fromOpaque($0!).release() }
        let none: NativeTable.DestroyFn = { _ in }
        put(NativeViews.tableMajor, 0)
        put(UInt32(bytes.count), 4)
        put(UnsafeRawPointer(roster), 8)
        put(unsafeBitCast(create, to: UnsafeRawPointer.self), 16)
        put(unsafeBitCast(view, to: UnsafeRawPointer.self), 24)
        put(unsafeBitCast(set, to: UnsafeRawPointer.self), 32)
        put(unsafeBitCast(destroy, to: UnsafeRawPointer.self), 48)
        put(unsafeBitCast(input, to: UnsafeRawPointer.self), 64)
        for offset in [72, 80, 88, 96] { put(unsafeBitCast(none, to: UnsafeRawPointer.self), offset) }
        put(unsafeBitCast(focus, to: UnsafeRawPointer.self), 112)
        return bytes
    }()
}
#endif
