import AppKit
import ServiceManagement

/// Answers for `SMAppService` and for the opening event, so that no test reads or changes the
/// login items of this Mac.
enum DoubleLaunch: ExactLaunchPart {
  static func launch() throws -> () -> Void {
    let service = SMAppService.self
    Double.exchange(service, "status", #selector(getter: Double.status))
    Double.exchange(service, "registerAndReturnError:", #selector(Double.register(_:)))
    Double.exchange(service, "unregisterAndReturnError:", #selector(Double.unregister(_:)))
    if CommandLine.arguments.contains("--by-login") {
      Double.exchange(
        NSAppleEventManager.self, "currentAppleEvent", #selector(Double.currentAppleEvent))
    }
    // AppKit sends this before the first window. A background launch has no AppKit event loop.
    (NSApp.delegate as! ExactMacAppDelegate).applicationDidFinishLaunching(
      Notification(name: NSApplication.didFinishLaunchingNotification))
    return {}
  }
}

private final class Double: NSObject {
  nonisolated(unsafe) static var enabled = false

  static func exchange(_ type: AnyClass, _ name: String, _ double: Selector) {
    let original = class_getInstanceMethod(type, Selector((name)))!
    method_setImplementation(
      original, method_getImplementation(class_getInstanceMethod(Double.self, double)!))
  }

  @objc var status: Int {
    (Self.enabled ? SMAppService.Status.enabled : .notRegistered).rawValue
  }

  @objc func register(_: UnsafeMutablePointer<NSError?>?) -> Bool {
    print("register")
    Self.enabled = true
    return true
  }

  @objc func unregister(_: UnsafeMutablePointer<NSError?>?) -> Bool {
    print("unregister")
    Self.enabled = false
    return true
  }

  @objc func currentAppleEvent() -> NSAppleEventDescriptor? {
    let event = NSAppleEventDescriptor(
      eventClass: AEEventClass(kCoreEventClass), eventID: AEEventID(kAEOpenApplication),
      targetDescriptor: nil, returnID: AEReturnID(kAutoGenerateReturnID), transactionID: 0)
    event.setParam(
      .init(enumCode: OSType(keyAELaunchedAsLogInItem)), forKeyword: AEKeyword(keyAEPropData))
    return event
  }
}
