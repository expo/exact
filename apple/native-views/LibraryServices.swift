// Apple host bridge for compiled app-code Step 5a services (LLP 1279 step 5, P12).
// All mutable state hangs off per-session `ExactLibraryServicesHost` (zero global mutable state).

import Foundation
import LocalAuthentication
import UniformTypeIdentifiers

#if canImport(UIKit)
  import UIKit
#elseif canImport(AppKit)
  import AppKit
#endif

final class ExpireBox: @unchecked Sendable {
  typealias Callback = @convention(c) (UnsafeMutableRawPointer?, Bool) -> Void
  private let lock = NSLock()
  private var ctx: UnsafeMutableRawPointer?
  private let cb: Callback

  init(_ ctx: UnsafeMutableRawPointer?, _ cb: @escaping Callback) {
    self.ctx = ctx
    self.cb = cb
  }

  private func take() -> UnsafeMutableRawPointer? {
    lock.withLock {
      defer { ctx = nil }
      return ctx
    }
  }

  func fire() { if let raw = take() { cb(raw, true) } }
  func disarm() { _ = take() }
  deinit { if let raw = take() { cb(raw, false) } }
}

private struct AuthEntry {
  let opening: UInt64
  let request: UInt64
  weak var context: LAContext?
}

private struct PickKey: Hashable {
  let opening: UInt64
  let request: UInt64
}

final class PickContinuation: @unchecked Sendable {
  typealias Done =
    @convention(c) (UnsafeMutableRawPointer?, Bool, UnsafePointer<UInt8>?, Int) -> Void
  private let lock = NSLock()
  private var ctx: UnsafeMutableRawPointer?
  private let done: Done
  #if canImport(UIKit)
    var controller: UIDocumentPickerViewController?
    var delegate: AnyObject?
  #elseif canImport(AppKit)
    var panel: NSOpenPanel?
  #endif

  init(_ ctx: UnsafeMutableRawPointer?, _ done: @escaping Done) {
    self.ctx = ctx
    self.done = done
  }

  func resolve(ok: Bool, bytes: [UInt8]) {
    let raw = lock.withLock {
      defer { ctx = nil }
      return ctx
    }
    guard let raw else { return }
    bytes.withUnsafeBufferPointer { done(raw, ok, $0.baseAddress, $0.count) }
  }

  func fail(_ message: String) { resolve(ok: false, bytes: Array(message.utf8)) }
  deinit { fail("E_CANCELLED:picker released") }
}

#if canImport(UIKit)
  @MainActor
  private final class IosPickerDelegate: NSObject, UIDocumentPickerDelegate,
    UIAdaptivePresentationControllerDelegate
  {
    private let onResult: ([URL]?) -> Void
    init(_ onResult: @escaping ([URL]?) -> Void) { self.onResult = onResult }
    func documentPicker(_: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
      onResult(urls)
    }
    func documentPickerWasCancelled(_: UIDocumentPickerViewController) { onResult(nil) }
    func presentationControllerDidDismiss(_: UIPresentationController) { onResult(nil) }
  }
#endif

private final class MainResultBox<T>: @unchecked Sendable {
  var done = false
  var value: T?
}

/// Per-session Apple services owner for compiled app code (P12).
public final class ExactLibraryServicesHost: @unchecked Sendable {
  private let lock = NSLock()
  private let lifeLock = NSLock()
  private let mainCond = NSCondition()
  private weak var presenter: AnyObject?
  private var closed = false
  private var lifePusher: UnsafeMutableRawPointer?
  private var nextTaskId: UInt64 = 0
  private var nextLeaseId: UInt64 = 0
  private var observers: [NSObjectProtocol] = []
  private var activeAuth: [AuthEntry] = []
  private var activePickers: [PickKey: PickContinuation] = [:]
  private var activeLeases: [UInt64: URL] = [:]

  #if canImport(UIKit)
    private var uiTasks: [UInt64: UIBackgroundTaskIdentifier] = [:]
  #elseif canImport(AppKit)
    private var activities: [UInt64: NSObjectProtocol] = [:]
    private var macBgTasks: [String: NSBackgroundActivityScheduler] = [:]
    private var memorySource: DispatchSourceMemoryPressure?
  #endif

  public init(presenter: AnyObject? = nil) { self.presenter = presenter }
  deinit { stop() }

  func attachLifePusher(_ pusher: UnsafeMutableRawPointer) {
    lifeLock.withLock {
      if closed { exact_library_life_free(pusher) } else { lifePusher = pusher }
    }
    startLifeObserver { [weak self] kind, taskId in
      self?.lifeLock.withLock {
        if let p = self?.lifePusher { exact_library_push_life(p, kind, taskId) }
      }
    }
  }

  public func startLifeObserver(deliver: @escaping @Sendable (UInt8, UInt64) -> Void) {
    let nc = NotificationCenter.default
    #if canImport(UIKit)
      let pairs: [(Notification.Name, UInt8)] = [
        (UIApplication.willEnterForegroundNotification, 1),
        (UIApplication.didEnterBackgroundNotification, 2),
        (UIApplication.didReceiveMemoryWarningNotification, 3),
      ]
    #elseif canImport(AppKit)
      let pairs: [(Notification.Name, UInt8)] = [
        (NSApplication.didBecomeActiveNotification, 1),
        (NSApplication.didResignActiveNotification, 2),
      ]
      let src = DispatchSource.makeMemoryPressureSource(
        eventMask: [.warning, .critical], queue: .global(qos: .utility))
      src.setEventHandler { deliver(3, 0) }
      src.resume()
      lock.withLock { memorySource = src }
    #else
      let pairs: [(Notification.Name, UInt8)] = []
    #endif
    let added = pairs.map { name, kind in
      nc.addObserver(forName: name, object: nil, queue: nil) { _ in deliver(kind, 0) }
    }
    lock.withLock {
      if closed {
        for obs in added { nc.removeObserver(obs) }
        #if canImport(AppKit)
          memorySource?.cancel()
          memorySource = nil
        #endif
      } else {
        observers.append(contentsOf: added)
      }
    }
  }

  func runOnMainAbortable<T>(_ body: @escaping @MainActor () -> T) -> T? {
    if Thread.isMainThread {
      guard lock.withLock({ !closed }) else { return nil }
      return MainActor.assumeIsolated(body)
    }
    let box = MainResultBox<T>()
    mainCond.lock()
    if lock.withLock({ closed }) {
      mainCond.unlock()
      return nil
    }
    DispatchQueue.main.async { [weak self] in
      guard let self else { return }
      let result: T? =
        self.lock.withLock({ !self.closed }) ? MainActor.assumeIsolated(body) : nil
      self.mainCond.lock()
      box.value = result
      box.done = true
      self.mainCond.broadcast()
      self.mainCond.unlock()
    }
    while !box.done && !lock.withLock({ closed }) {
      mainCond.wait()
    }
    let out = box.done ? box.value : nil
    mainCond.unlock()
    return out
  }

  public func beginBackgroundTask(
    name: String, onExpiring: @escaping @Sendable (UInt64) -> Void
  ) -> (taskId: UInt64, remainingMs: UInt64?)? {
    let id: UInt64? = lock.withLock {
      guard !closed else { return nil }
      nextTaskId += 1
      return nextTaskId
    }
    guard let id else { return nil }
    #if canImport(UIKit)
      let started: (UIBackgroundTaskIdentifier, UInt64?)? = runOnMainAbortable { [weak self] in
        let uiId = UIApplication.shared.beginBackgroundTask(withName: name) { [weak self] in
          onExpiring(id)
          self?.endBackgroundTask(id)
        }
        let rem = UIApplication.shared.backgroundTimeRemaining
        let remainingMs = (rem.isFinite && rem >= 0 && rem < 1e9) ? UInt64(rem * 1000.0) : nil
        return (uiId, remainingMs)
      }
      guard let (uiId, remainingMs) = started, uiId != .invalid else { return nil }
      let ok = lock.withLock {
        guard !closed else { return false }
        uiTasks[id] = uiId
        return true
      }
      if !ok {
        DispatchQueue.main.async { UIApplication.shared.endBackgroundTask(uiId) }
        return nil
      }
      return (id, remainingMs)
    #elseif canImport(AppKit)
      let token = ProcessInfo.processInfo.beginActivity(
        options: [.userInitiated, .suddenTerminationDisabled, .automaticTerminationDisabled],
        reason: name)
      let ok = lock.withLock {
        guard !closed else { return false }
        activities[id] = token
        return true
      }
      if !ok {
        ProcessInfo.processInfo.endActivity(token)
        return nil
      }
      return (id, nil)
    #else
      return (id, nil)
    #endif
  }

  public func endBackgroundTask(_ id: UInt64) {
    #if canImport(UIKit)
      if let uiId = lock.withLock({ uiTasks.removeValue(forKey: id) }), uiId != .invalid {
        DispatchQueue.main.async { UIApplication.shared.endBackgroundTask(uiId) }
      }
    #elseif canImport(AppKit)
      if let token = lock.withLock({ activities.removeValue(forKey: id) }) {
        ProcessInfo.processInfo.endActivity(token)
      }
    #endif
  }

  public static func makeAuthContext(prompt: String?) -> LAContext {
    let context = LAContext()
    if let prompt, !prompt.isEmpty { context.localizedReason = prompt }
    return context
  }

  func makeTrackedAuthContext(
    opening: UInt64, request: UInt64, prompt: String?
  ) -> LAContext? {
    lock.withLock {
      guard !closed else { return nil }
      activeAuth.removeAll { $0.context == nil }
      let ctx = Self.makeAuthContext(prompt: prompt)
      activeAuth.append(AuthEntry(opening: opening, request: request, context: ctx))
      return ctx
    }
  }

  func cancelAuth(opening: UInt64, request: UInt64) {
    let hits: [LAContext] = lock.withLock {
      var list: [LAContext] = []
      activeAuth.removeAll { entry in
        guard let ctx = entry.context else { return true }
        let hit = entry.opening == opening && (request == 0 || entry.request == request)
        if hit { list.append(ctx) }
        return hit
      }
      return list
    }
    for ctx in hits { ctx.invalidate() }
  }

  public static func appFolders(appGroupId: String?) -> (
    data: String, caches: String, temp: String, shared: String?, assets: String?
  ) {
    let fm = FileManager.default
    let dataUrl =
      fm.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
      ?? URL(fileURLWithPath: NSTemporaryDirectory())
    let cachesUrl =
      fm.urls(for: .cachesDirectory, in: .userDomainMask).first
      ?? URL(fileURLWithPath: NSTemporaryDirectory())
    try? fm.createDirectory(at: dataUrl, withIntermediateDirectories: true)
    try? fm.createDirectory(at: cachesUrl, withIntermediateDirectories: true)
    let shared = appGroupId.flatMap {
      fm.containerURL(forSecurityApplicationGroupIdentifier: $0)?.path
    }
    let assets = Bundle.main.resourceURL?.appendingPathComponent("assets").path
    return (dataUrl.path, cachesUrl.path, NSTemporaryDirectory(), shared, assets)
  }

  public static func bookmark(for url: URL) throws -> String {
    let accessed = url.startAccessingSecurityScopedResource()
    defer { if accessed { url.stopAccessingSecurityScopedResource() } }
    #if os(macOS)
      let opts: URL.BookmarkCreationOptions = [.withSecurityScope]
    #else
      let opts: URL.BookmarkCreationOptions = [.minimalBookmark]
    #endif
    return try url.bookmarkData(
      options: opts, includingResourceValuesForKeys: nil, relativeTo: nil
    ).base64EncodedString()
  }

  public func openPicked(bookmark base64: String) throws -> (leaseId: UInt64, path: String) {
    guard let data = Data(base64Encoded: base64) else {
      throw NSError(
        domain: "ExactFiles", code: 1, userInfo: [NSLocalizedDescriptionKey: "invalid bookmark"])
    }
    var stale = false
    #if os(macOS)
      let opts: URL.BookmarkResolutionOptions = [.withSecurityScope]
    #else
      let opts: URL.BookmarkResolutionOptions = []
    #endif
    let url = try URL(
      resolvingBookmarkData: data, options: opts, relativeTo: nil, bookmarkDataIsStale: &stale)
    _ = url.startAccessingSecurityScopedResource()
    let leaseId: UInt64? = lock.withLock {
      guard !closed else { return nil }
      nextLeaseId += 1
      activeLeases[nextLeaseId] = url
      return nextLeaseId
    }
    guard let leaseId else {
      url.stopAccessingSecurityScopedResource()
      throw NSError(
        domain: "ExactFiles", code: 2, userInfo: [NSLocalizedDescriptionKey: "session closed"])
    }
    return (leaseId, url.path)
  }

  public func releasePicked(leaseId: UInt64) {
    lock.withLock { activeLeases.removeValue(forKey: leaseId) }?
      .stopAccessingSecurityScopedResource()
  }

  func startPick(
    opening: UInt64, request: UInt64, isDir: Bool, multiple: Bool, types: [String],
    continuation: PickContinuation
  ) {
    let key = PickKey(opening: opening, request: request)
    guard
      lock.withLock({
        guard !closed else { return false }
        activePickers[key] = continuation
        return true
      })
    else {
      continuation.fail("E_CANCELLED:session closed")
      return
    }
    let utTypes = resolveContentTypes(types, isDir: isDir)
    DispatchQueue.main.async { [weak self] in
      guard let self else { return continuation.fail("E_CANCELLED:session closed") }
      self.presentPickerOnMain(
        key: key, isDir: isDir, multiple: multiple, utTypes: utTypes, continuation: continuation)
    }
  }

  @MainActor
  private func presentPickerOnMain(
    key: PickKey, isDir: Bool, multiple: Bool, utTypes: [UTType], continuation: PickContinuation
  ) {
    guard lock.withLock({ !closed && activePickers[key] === continuation }) else {
      return continuation.fail("E_CANCELLED:picker cancelled")
    }
    #if canImport(UIKit)
      guard let vc = resolvePresentingViewController() else {
        _ = lock.withLock { activePickers.removeValue(forKey: key) }
        return continuation.fail("E_UNAVAILABLE:no active view controller")
      }
      let picker = UIDocumentPickerViewController(forOpeningContentTypes: utTypes, asCopy: false)
      picker.allowsMultipleSelection = !isDir && multiple
      let delegate = IosPickerDelegate { [weak self] urls in
        self?.finishPick(key: key, continuation: continuation, urls: urls)
      }
      picker.delegate = delegate
      picker.presentationController?.delegate = delegate
      continuation.controller = picker
      continuation.delegate = delegate
      vc.present(picker, animated: true)
    #elseif canImport(AppKit)
      let panel = NSOpenPanel()
      panel.canChooseDirectories = isDir
      panel.canChooseFiles = !isDir
      panel.allowsMultipleSelection = !isDir && multiple
      if !isDir && !utTypes.isEmpty { panel.allowedContentTypes = utTypes }
      continuation.panel = panel
      let done: (NSApplication.ModalResponse) -> Void = { [weak self] resp in
        self?.finishPick(key: key, continuation: continuation, urls: resp == .OK ? panel.urls : nil)
      }
      if let view = presenter as? NSView, let window = view.window ?? NSApp.keyWindow {
        panel.beginSheetModal(for: window, completionHandler: done)
      } else {
        panel.begin(completionHandler: done)
      }
    #else
      _ = lock.withLock { activePickers.removeValue(forKey: key) }
      continuation.fail("E_UNSUPPORTED:document picker unavailable")
    #endif
  }

  private func finishPick(key: PickKey, continuation: PickContinuation, urls: [URL]?) {
    let removed = lock.withLock {
      guard activePickers[key] === continuation else { return false }
      activePickers.removeValue(forKey: key)
      return true
    }
    guard removed else { return }
    guard let urls, !urls.isEmpty else {
      return continuation.fail("E_CANCELLED:user cancelled file picker")
    }
    do {
      var encoded: [UInt8] = []
      appendU32(UInt32(urls.count), to: &encoded)
      for url in urls {
        appendString(try Self.bookmark(for: url), to: &encoded)
        appendString(url.lastPathComponent, to: &encoded)
        let isDir = (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
        encoded.append(isDir ? 1 : 0)
        appendString(url.path, to: &encoded)
      }
      continuation.resolve(ok: true, bytes: encoded)
    } catch {
      continuation.fail("E_IO:\(error.localizedDescription)")
    }
  }

  func cancelPick(opening: UInt64, request: UInt64) {
    let cancelled: [PickContinuation] = lock.withLock {
      let keys = activePickers.keys.filter {
        $0.opening == opening && (request == 0 || $0.request == request)
      }
      return keys.compactMap { activePickers.removeValue(forKey: $0) }
    }
    dismissPickers(cancelled, reason: "E_CANCELLED:picker cancelled")
  }

  private func dismissPickers(_ pickers: [PickContinuation], reason: String) {
    guard !pickers.isEmpty else { return }
    for cont in pickers { cont.fail(reason) }
    DispatchQueue.main.async {
      for cont in pickers {
        #if canImport(UIKit)
          cont.controller?.dismiss(animated: false)
          cont.controller = nil
          cont.delegate = nil
        #elseif canImport(AppKit)
          if let panel = cont.panel {
            if let parent = panel.sheetParent {
              parent.endSheet(panel, returnCode: .cancel)
            } else {
              panel.cancel(nil)
            }
          }
          cont.panel = nil
        #endif
      }
    }
  }

  #if canImport(UIKit)
    @MainActor
    private func resolvePresentingViewController() -> UIViewController? {
      var base: UIViewController?
      if let view = presenter as? UIView {
        var r: UIResponder? = view
        while let cur = r {
          if let vc = cur as? UIViewController {
            base = vc
            break
          }
          r = cur.next
        }
        base = base ?? view.window?.rootViewController
      }
      if base == nil {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        base =
          scenes.first(where: { $0.activationState == .foregroundActive })?.keyWindow?
          .rootViewController ?? scenes.first?.keyWindow?.rootViewController
      }
      while let next = base?.presentedViewController { base = next }
      return base
    }
  #elseif canImport(AppKit)
    func macBackgroundOp(
      action: UInt8, taskId: String, source: String, earliestMs: Int64,
      invoke: @escaping @Sendable (String) -> Void
    ) -> String? {
      if action == 3 {
        lock.withLock { macBgTasks.removeValue(forKey: taskId) }?.invalidate()
        return nil
      }
      guard lock.withLock({ !closed }) else { return "session closed" }
      let sched = NSBackgroundActivityScheduler(
        identifier: "\(Bundle.main.bundleIdentifier ?? "dev.exact.app").bg.\(taskId)")
      sched.qualityOfService = .utility
      sched.repeats = action == 1
      let sec = max(1.0, Double(earliestMs > 0 ? earliestMs : 60_000) / 1000.0)
      sched.interval = sec
      sched.tolerance = min(sec * 0.2, 60.0)
      let prev = lock.withLock { () -> NSBackgroundActivityScheduler? in
        guard !closed else { return nil }
        defer { macBgTasks[taskId] = sched }
        return macBgTasks[taskId]
      }
      prev?.invalidate()
      sched.schedule { completion in
        if sched.shouldDefer { return completion(.deferred) }
        invoke(source)
        completion(.finished)
      }
      return nil
    }
  #endif

  public func stop() {
    let pusher = lifeLock.withLock {
      defer { lifePusher = nil }
      return lifePusher
    }
    let (obs, auth, pickers, leases, tasks):
      ([NSObjectProtocol], [LAContext], [PickContinuation], [URL], [Any]) = lock.withLock {
        closed = true
        defer {
          observers.removeAll()
          activeAuth.removeAll()
          activePickers.removeAll()
          activeLeases.removeAll()
        }
        #if canImport(UIKit)
          defer { uiTasks.removeAll() }
          let t: [Any] = Array(uiTasks.values)
        #elseif canImport(AppKit)
          memorySource?.cancel()
          memorySource = nil
          for sched in macBgTasks.values { sched.invalidate() }
          macBgTasks.removeAll()
          defer { activities.removeAll() }
          let t: [Any] = Array(activities.values)
        #else
          let t: [Any] = []
        #endif
        return (
          observers, activeAuth.compactMap(\.context), Array(activePickers.values),
          Array(activeLeases.values), t
        )
      }
    mainCond.lock()
    mainCond.broadcast()
    mainCond.unlock()
    for o in obs { NotificationCenter.default.removeObserver(o) }
    if let pusher { exact_library_life_free(pusher) }
    for ctx in auth { ctx.invalidate() }
    dismissPickers(pickers, reason: "E_CANCELLED:session closed")
    for url in leases { url.stopAccessingSecurityScopedResource() }
    #if canImport(UIKit)
      for case let uiId as UIBackgroundTaskIdentifier in tasks where uiId != .invalid {
        DispatchQueue.main.async { UIApplication.shared.endBackgroundTask(uiId) }
      }
    #elseif canImport(AppKit)
      for case let token as NSObjectProtocol in tasks {
        ProcessInfo.processInfo.endActivity(token)
      }
    #endif
  }
}

private func resolveContentTypes(_ types: [String], isDir: Bool) -> [UTType] {
  if isDir { return [.folder] }
  let resolved: [UTType] = types.compactMap { raw in
    guard !raw.isEmpty else { return nil }
    if let ut = UTType(raw) { return ut }
    if raw.contains("/") { return UTType(mimeType: raw) }
    return UTType(filenameExtension: raw.hasPrefix(".") ? String(raw.dropFirst()) : raw)
  }
  return resolved.isEmpty ? [.item] : resolved
}

private func appendU32(_ v: UInt32, to out: inout [UInt8]) {
  out.append(contentsOf: [
    UInt8(truncatingIfNeeded: v), UInt8(truncatingIfNeeded: v >> 8),
    UInt8(truncatingIfNeeded: v >> 16), UInt8(truncatingIfNeeded: v >> 24),
  ])
}

private func appendString(_ s: String, to out: inout [UInt8]) {
  let bytes = Array(s.utf8)
  appendU32(UInt32(bytes.count), to: &out)
  out.append(contentsOf: bytes)
}

private func decodeUtf8(_ ptr: UnsafePointer<UInt8>?, _ len: Int) -> String {
  guard let ptr, len > 0 else { return "" }
  return String(decoding: UnsafeBufferPointer(start: ptr, count: len), as: UTF8.self)
}

func exactWithAppleFolders<R>(
  appGroupId: String?, _ body: (UnsafePointer<ExactAppleFolders>) -> R
) -> R {
  let f = ExactLibraryServicesHost.appFolders(appGroupId: appGroupId)
  let (d, c, t, s, a) = (
    Array(f.data.utf8), Array(f.caches.utf8), Array(f.temp.utf8),
    Array((f.shared ?? "").utf8), Array((f.assets ?? "").utf8)
  )
  return d.withUnsafeBufferPointer { db in
    c.withUnsafeBufferPointer { cb in
      t.withUnsafeBufferPointer { tb in
        s.withUnsafeBufferPointer { sb in
          a.withUnsafeBufferPointer { ab in
            var folders = ExactAppleFolders(
              data: db.baseAddress, data_len: db.count, caches: cb.baseAddress,
              caches_len: cb.count,
              temp: tb.baseAddress, temp_len: tb.count, shared: sb.baseAddress,
              shared_len: sb.count,
              assets: ab.baseAddress, assets_len: ab.count)
            return withUnsafePointer(to: &folders, body)
          }
        }
      }
    }
  }
}

private func hostFrom(_ ptr: UnsafeMutableRawPointer?) -> ExactLibraryServicesHost? {
  ptr.map { Unmanaged<ExactLibraryServicesHost>.fromOpaque($0).takeUnretainedValue() }
}

func installLibraryServices(_ worker: UnsafeMutableRawPointer, _ presenter: AnyObject?)
  -> AnyObject?
{
  let host = ExactLibraryServicesHost(presenter: presenter)
  let retained = Unmanaged.passRetained(host).toOpaque()
  var hooks = ExactAppleServicesHooks(
    release_host: { ptr in
      if let ptr { Unmanaged<ExactLibraryServicesHost>.fromOpaque(ptr).takeRetainedValue().stop() }
    },
    begin_task: { ptr, namePtr, nameLen, expireCtx, onExpire, outId, outRem in
      guard let host = hostFrom(ptr), let onExpire else { return false }
      let box = ExpireBox(expireCtx, onExpire)
      guard
        let res = host.beginBackgroundTask(
          name: decodeUtf8(namePtr, nameLen), onExpiring: { _ in box.fire() })
      else {
        box.disarm()
        return false
      }
      outId?.pointee = res.taskId
      outRem?.pointee = res.remainingMs.map { Int64(min($0, UInt64(Int64.max))) } ?? -1
      return true
    },
    end_task: { ptr, id in hostFrom(ptr)?.endBackgroundTask(id) },
    make_la_context: { ptr, opening, req, _, promptPtr, promptLen in
      guard let host = hostFrom(ptr) else { return nil }
      let prompt = decodeUtf8(promptPtr, promptLen)
      guard
        let ctx = host.makeTrackedAuthContext(
          opening: opening, request: req, prompt: prompt.isEmpty ? nil : prompt)
      else { return nil }
      return UnsafeRawPointer(Unmanaged.passRetained(ctx).toOpaque())
    },
    cancel_la: { ptr, opening, req in hostFrom(ptr)?.cancelAuth(opening: opening, request: req) },
    pick_files: { ptr, opening, req, isDir, multiple, _, typesPtr, typesLen, ctx, done in
      guard let done else { return }
      let cont = PickContinuation(ctx, done)
      guard let host = hostFrom(ptr) else { return cont.fail("E_CANCELLED:missing host") }
      let raw = decodeUtf8(typesPtr, typesLen)
      let types = raw.isEmpty ? [] : raw.split(separator: "\0").map(String.init)
      host.startPick(
        opening: opening, request: req, isDir: isDir, multiple: multiple, types: types,
        continuation: cont)
    },
    cancel_pick: { ptr, opening, req in hostFrom(ptr)?.cancelPick(opening: opening, request: req) },
    open_picked: { ptr, bmPtr, bmLen, _, outLease, ctx, done in
      guard let host = hostFrom(ptr), let done else { return false }
      do {
        let opened = try host.openPicked(bookmark: decodeUtf8(bmPtr, bmLen))
        outLease?.pointee = opened.leaseId
        Array(opened.path.utf8).withUnsafeBufferPointer {
          done(ctx, true, $0.baseAddress, $0.count)
        }
        return true
      } catch {
        Array("E_IO:\(error.localizedDescription)".utf8).withUnsafeBufferPointer {
          done(ctx, false, $0.baseAddress, $0.count)
        }
        return false
      }
    },
    release_picked: { ptr, id in hostFrom(ptr)?.releasePicked(leaseId: id) },
    bg_op: { ptr, act, tidP, tidL, kP, kL, sP, sL, ms, net, pwr, ctx, done in
      let err = exactLibraryBackgroundOp(
        hostFrom(ptr), act, decodeUtf8(tidP, tidL), decodeUtf8(kP, kL), decodeUtf8(sP, sL), ms,
        net, pwr)
      if let err {
        Array(err.utf8).withUnsafeBufferPointer { done?(ctx, false, $0.baseAddress, $0.count) }
        return false
      }
      done?(ctx, true, nil, 0)
      return true
    }
  )
  let pusher: UnsafeMutableRawPointer? = exactWithAppleFolders(appGroupId: exactLibraryAppGroupId())
  {
    folders in
    withUnsafePointer(to: &hooks) {
      exact_library_services_install(worker, retained, $0, folders, nil, 0)
    }
  }
  guard let pusher else {
    host.stop()
    return nil
  }
  host.attachLifePusher(pusher)
  return host
}

func closeLibraryServices(_ services: AnyObject?) {
  (services as? ExactLibraryServicesHost)?.stop()
}

final class ExactBgCancel: @unchecked Sendable {
  private let lock = NSLock()
  private var raw: UnsafeMutableRawPointer?

  init() {
    self.raw = exact_library_background_cancel_new()
  }

  var pointer: UnsafeMutableRawPointer? {
    lock.lock()
    defer { lock.unlock() }
    return raw
  }

  func trigger() {
    lock.lock()
    if let raw { exact_library_background_cancel_trigger(raw) }
    lock.unlock()
  }

  func close() {
    lock.lock()
    let ptr = raw
    raw = nil
    lock.unlock()
    if let ptr { exact_library_background_cancel_free(ptr) }
  }
}
