import Combine
import Security

// First exercise the linked device provider. Then replay the answers and the refusal
// declared in the test through the same driver.
@MainActor
private final class SuiteModules {
  let native = WatchModules()
  private var replies = [String: Data]()
  private var fail: String?

  func close() { native.close() }

  func answer(_ operation: String, with json: String) {
    replies[operation] = Data(json.utf8)
  }

  func refuse(_ operation: String) { fail = operation }

  func run(_ requests: [WatchRequest], post: @escaping @MainActor (WatchReply) async -> Bool) {
    for request in requests {
      guard case .start(let context, let target, _) = request,
        let operation = target.split(separator: ".").last.map(String.init),
        let reply = replies[operation]
      else {
        native.run([request], post: post)
        continue
      }
      let ok = operation != fail
      let data = ok ? reply : Data("PermissionDenied".utf8)
      Task { _ = await post(.finish(context.requestId, ok, data)) }
    }
  }
}

// Each program owns its library, including across a screen reload. Keep the image mapped
// until process exit because teardown of a worker can outlive the last frame.
struct Program: Decodable, Sendable {
  let label: String
  let script: String
  let port: Int
  @TaskLocal static var entry: (@convention(c) () -> UnsafeRawPointer?)?
  @TaskLocal static var plan = "watch.plan"

  func load() throws -> @convention(c) () -> UnsafeRawPointer? {
    let file = Bundle.main.bundleURL.appendingPathComponent("Frameworks/\(label).dylib")
    guard let image = dlopen(file.path, RTLD_NOW | RTLD_LOCAL),
      let symbol = dlsym(image, "exact_app_libraries")
    else { throw WatchRefusal(String(cString: dlerror())) }
    return unsafeBitCast(symbol, to: (@convention(c) () -> UnsafeRawPointer?).self)
  }
}

@_cdecl("exact_app_libraries")
func suiteLibraries() -> UnsafeRawPointer? {
  Program.entry?()
}

func report(_ message: String) {
  try! message.write(
    to: FileManager.default.temporaryDirectory.appendingPathComponent("progress"), atomically: true,
    encoding: .utf8)
}

@MainActor
private final class Screen {
  let model: WatchModel
  var ack: AnyCancellable?
  var error: AnyCancellable?
  private var observation: AnyCancellable?

  // A synchronous answer may replace the pending frame while the script is reading it.
  func frames() -> AsyncStream<WatchFrame> {
    let pair = AsyncStream<WatchFrame>.makeStream(bufferingPolicy: .bufferingNewest(1))
    observation = model.$frame.compactMap { $0 }.sink { pair.continuation.yield($0) }
    return pair.stream
  }

  init(_ delegate: WatchAppDelegate) {
    model = WatchModel(servicesDelegate: delegate)
    if model.frame == nil {
      model.post(.size(WatchSize(width: 198, height: 242, font: 17)))
    }
    ack = model.$frame.sink { [weak model] frame in
      if let frame { model?.post(.shown(frame.ack)) }
    }
    error = model.$failure.sink { reason in
      if let reason { report("ERROR " + Program.plan + " " + reason) }
    }
    model.setActive(true)
  }

  func expect(_ name: String, _ value: String?, _ step: String) async throws -> WatchItem {
    for await frame in frames() {
      let items = frame.items
      report(step + " " + items.map { "\($0.name)=\($0.title)" }.joined(separator: "|"))
      if let item = items.first(where: { $0.name == name && (value == nil || $0.title == value) }) {
        return item
      }
    }
    throw WatchRefusal(step)
  }
}

extension Program {
  @MainActor func run(_ delegate: WatchAppDelegate) async throws {
    let fm = FileManager.default
    if label.hasSuffix("-background") {
      let data = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
      try? fm.removeItem(at: data.appendingPathComponent("private/bg-status.txt"))
    }
    var screen = Screen(delegate)
    if label.hasSuffix("-packages") {
      guard let target = try await screen.expect("run", nil, label).target else {
        throw WatchRefusal(label)
      }
      screen.model.post(.press(target))
      for await frame in screen.frames() {
        guard let summary = frame.items.first(where: { $0.name == "summary" })?.title else {
          continue
        }
        report(label + " device=" + summary)
        if summary.hasPrefix("watchos:") {
          let parts = summary.split(separator: ":")
          guard parts.count == 4, Int(parts[1]) == ProcessInfo.processInfo.activeProcessorCount,
            Int(parts[3]) != nil
          else { throw WatchRefusal(summary) }
          break
        }
      }
    }
    for line in script.split(separator: "\n").map({ $0.trimmingCharacters(in: .whitespaces) }) {
      let quoted = line.components(separatedBy: "\"")
      let step = label + " " + line
      report(step)
      if line.hasPrefix("answer call ") {
        screen.model.modules.answer(quoted[1], with: line.components(separatedBy: " with ")[1])
      } else if line.hasPrefix("fail call ") {
        screen.model.modules.refuse(quoted[1])
      } else if line.hasPrefix("tap ") {
        let name = quoted[1]
        if label == "rs-supplement" && name == "events" {
          delegate.applicationDidEnterBackground()
          delegate.applicationWillEnterForeground()
          delegate.applicationDidBecomeActive()
          delegate.applicationDidEnterBackground()
        }
        if label.hasSuffix("-http_stream") && ["next", "rest"].contains(name) {
          _ = try await URLSession.shared.data(
            from: URL(string: "http://127.0.0.1:\(port)/\(name)")!)
        }
        guard let target = try await screen.expect(name, nil, step).target else {
          throw WatchRefusal(step)
        }
        screen.model.post(.press(target))
      } else if line.hasPrefix("expect text ") {
        let value = quoted[3].replacingOccurrences(
          of: "platform:hostless:", with: "platform:watchos:"
        ).replacingOccurrences(of: "refused:E_DENIED", with: "refused:PermissionDenied")
        _ = try await screen.expect(quoted[1], value, step)
      } else if line.hasPrefix("expect tree has ") {
        _ = try await screen.expect(quoted[1], nil, step)
      } else if line == "reload" {
        screen = Screen(delegate)
      } else if line.hasPrefix("stored secret ") || line.hasPrefix("expect stored secret ") {
        var key: [CFString: Any] = [
          kSecClass: kSecClassGenericPassword, kSecAttrAccount: quoted[1],
          kSecAttrService: Bundle.main.bundleIdentifier! + "/exact.secrets",
          kSecUseDataProtectionKeychain: true,
        ]
        if line.hasPrefix("stored secret ") {
          SecItemDelete(key as CFDictionary)
          key[kSecValueData] = Data(quoted[3].utf8)
          guard SecItemAdd(key as CFDictionary, nil) == errSecSuccess else {
            throw WatchRefusal(step)
          }
        } else if SecItemCopyMatching(key as CFDictionary, nil) != errSecItemNotFound {
          throw WatchRefusal(step)
        }
      } else if line == "clock +6000" {
        let entry = Program.entry
        let done = await Task.detached {
          Program.$entry.withValue(entry) {
            exactWatchRunBackground(source: "bgTick", cancel: ExactBgCancel())
          }
        }.value
        guard done else { throw WatchRefusal(step) }
      } else if line.hasPrefix("clock +"), let ms = Int(line.dropFirst(7)) {
        // Preserve the authored pending checks and slow-reader pauses on the real clock.
        try await Task.sleep(for: .milliseconds(ms))
      }
    }
  }
}

private final class SessionTask: WKURLSessionRefreshBackgroundTask, @unchecked Sendable {
  var name = ""
  var completions = 0
  override var sessionIdentifier: String { name }
  override func setTaskCompletedWithSnapshot(_ snapshot: Bool) {
    precondition(!snapshot && Thread.isMainThread)
    completions += 1
  }
}

@MainActor
private func checkTransfers(_ delegate: WatchAppDelegate) async throws {
  let host = ExactLibraryTransfersHost.attached(to: WKApplication.shared())
  for order in ["early", "pair", "expired"] {
    let id = "dev.exact.suite." + order
    let listener: LibraryBackgroundTransferManager.OnUpdate = { _, _, _ in }
    let (manager, owner) = host.open(
      identifier: id, storeDir: defaultLibraryTransferStoreDir(),
      onUpdate: order == "expired" ? nil : listener)
    defer { manager.releaseOwner(listenerId: owner) }
    let first = SessionTask()
    first.name = id
    let second = SessionTask()
    second.name = id
    func finish() {
      manager.urlSessionDidFinishEvents(forBackgroundURLSession: .shared)
    }
    if order == "early" { finish() }
    delegate.handle([first])
    if order == "pair" { delegate.handle([second]) }
    if order == "expired" {
      guard let expire = first.expirationHandler else { throw WatchRefusal("missing expiry") }
      expire()
      await mainQueueDrained()
      guard first.completions == 1 else { throw WatchRefusal("expiry did not finish") }
    }
    if order != "early" { finish() }
    await mainQueueDrained()
    guard first.completions == 1 && second.completions == (order == "pair" ? 1 : 0) else {
      throw WatchRefusal("transfer " + order)
    }
  }
}

private func mainQueueDrained() async {
  await withCheckedContinuation { done in
    DispatchQueue.main.async { done.resume() }
  }
}

@main
struct WatchSuite: App {
  @WKApplicationDelegateAdaptor(WatchAppDelegate.self) private var delegate

  var body: some Scene {
    WindowGroup {
      Text("Watch suite").task {
        do {
          try await checkTransfers(delegate)
          let file = Bundle.main.bundleURL.appendingPathComponent("programs.json")
          let programs = try JSONDecoder().decode([Program].self, from: Data(contentsOf: file))
          for p in programs {
            report(p.label)
            try await Program.$entry.withValue(p.load()) {
              try await Program.$plan.withValue(p.label + ".plan") { try await p.run(delegate) }
            }
          }
          report("OK \(programs.count)")
        } catch {
          report("ERROR \(error)")
        }
      }
    }
  }
}
