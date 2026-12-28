import CoreFoundation
import Foundation

@MainActor class ExactModule { func destroy() {} }
struct CallContext {}
enum ModuleCallError: Error { case busy(resource: String) }
struct CallEvent: Sendable {
  let kind, id, displayName: String
  let video: Bool
  let token: String
}
protocol PKPushRegistryDelegate: AnyObject {}
protocol CXProviderDelegate: AnyObject {}
enum PKPushType { case voIP }
struct PKPushPayload { let dictionaryPayload: [String: Any] }
struct PKPushCredentials { let token: Data }
class PKPushRegistry {
  init(queue: DispatchQueue) {}
  weak var delegate: CallReceiver?
  var desiredPushTypes = Set<PKPushType>()
  @MainActor func send(_ fields: [String: Any], _ done: @escaping () -> Void) {
    delegate!.pushRegistry(
      self, didReceiveIncomingPushWith: PKPushPayload(dictionaryPayload: ["exact-call": fields]),
      for: .voIP, completion: done)
  }
}
class CXProviderConfiguration {
  var supportsVideo = false
  var maximumCallGroups = 1
}
struct CXHandle {
  enum Kind { case generic }
  let type: Kind
  let value: String
}
class CXCallUpdate {
  var localizedCallerName: String?
  var remoteHandle: CXHandle?
  var hasVideo = false
}
class CXProvider {
  enum Reason { case failed }
  init(configuration: CXProviderConfiguration) {}
  func setDelegate(_ receiver: CallReceiver, queue: DispatchQueue) {}
  var reports = [(UUID, CXCallUpdate, (Error?) -> Void)]()
  var ended = [UUID]()
  func reportNewIncomingCall(
    with id: UUID, update: CXCallUpdate, completion: @escaping (Error?) -> Void
  ) {
    reports.append((id, update, completion))
  }
  func reportCall(with id: UUID, endedAt: Date?, reason: Reason) { ended.append(id) }
  func invalidate() {}
}
class CXAnswerCallAction {
  let callUUID: UUID
  init(_ id: UUID) { callUUID = id }
  func fulfill() {}
  func fail() { fatalError() }
}
class CXEndCallAction: CXAnswerCallAction {}

@main struct Probe {
  @MainActor static func main() async throws {
    let module = ExactCallsModule()
    precondition(module.receiver == nil)
    module.launch()
    let receiver = module.receiver!
    module.launch()
    precondition(module.receiver === receiver)
    let push = receiver.registry
    let kit = receiver.provider
    precondition(push.desiredPushTypes == [.voIP])
    receiver.pushRegistry(push, didUpdate: PKPushCredentials(token: Data([1, 255])), for: .voIP)
    let a = UUID()
    let b = UUID()
    for id in [a, b] {
      push.send(["id": id.uuidString, "displayName": "Caller", "video": true]) {}
    }
    precondition(kit.reports.map { $0.0 } == [a, b])
    precondition(kit.reports.allSatisfy { $0.1.hasVideo && $0.1.localizedCallerName == "Caller" })
    for report in kit.reports.reversed() { report.2(nil) }
    receiver.provider(kit, perform: CXAnswerCallAction(a))
    receiver.provider(kit, perform: CXEndCallAction(b))
    receiver.provider(kit, perform: CXEndCallAction(a))
    var stream = module.callEvents(context: CallContext()).makeAsyncIterator()
    let token = try await stream.next()
    precondition(token?.token == "01ff")
    for (kind, id) in [("incoming", a), ("incoming", b), ("answer", a), ("decline", b), ("end", a)]
    {
      let event = try await stream.next()
      precondition(event?.kind == kind && event?.id == id.uuidString)
    }
    for fields: [String: Any] in [
      [:], ["id": a.uuidString, "displayName": "Caller", "video": true],
    ] {
      if !fields.isEmpty { module.destroy() }
      let count = kit.reports.count
      await withCheckedContinuation { done in
        push.send(fields) { done.resume() }
        precondition(kit.reports.count == count + 1)
        kit.reports[count].2(nil)
      }
      precondition(kit.ended.last == kit.reports[count].0)
      if fields.isEmpty {
        receiver.pushRegistry(push, didInvalidatePushTokenFor: .voIP)
        let revoked = try await stream.next()
        precondition(revoked?.kind == "token" && revoked?.token == "")
      }
    }
    let final = try await stream.next()
    precondition(final == nil && push.desiredPushTypes.isEmpty)
  }
}
