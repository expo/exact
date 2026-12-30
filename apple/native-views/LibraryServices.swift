// Apple host bridge for compiled app-code Step 5a services (LLP 1279 step 5, P12).
//
// Wires OS lifecycle events and background tasks (`UIApplication.beginBackgroundTask` on iOS,
// `ProcessInfo.beginActivity` on macOS), custom `LAContext` unlock prompts, standard app folders,
// security-scoped URL bookmarks, and headless `BGTaskScheduler` library invocation.
// All mutable state hangs off per-session `ExactLibraryServicesHost` (zero global mutable state).

import Foundation
import LocalAuthentication

#if canImport(UIKit)
  import UIKit
#elseif canImport(AppKit)
  import AppKit
#endif

/// Per-session Apple services owner for compiled app code (P12).
public final class ExactLibraryServicesHost: @unchecked Sendable {
  private let lock = NSLock()
  private var nextTaskId: UInt64 = 0
  private var nextLeaseId: UInt64 = 0
  private var observers: [NSObjectProtocol] = []
  private var activeLeases: [UInt64: URL] = [:]

  #if canImport(UIKit)
    private var uiTasks: [UInt64: UIBackgroundTaskIdentifier] = [:]
  #elseif canImport(AppKit)
    private var activities: [UInt64: NSObjectProtocol] = [:]
    private var memorySource: DispatchSourceMemoryPressure?
  #endif

  public init() {}

  deinit {
    stop()
  }

  /// Subscribes to system foreground, background, and memory-warning notifications, forwarding
  /// `(lifeKind, taskId)` matching `EXACT_LIFE_*` from `exact_library.h`.
  public func startLifeObserver(deliver: @escaping @Sendable (UInt8, UInt64) -> Void) {
    let nc = NotificationCenter.default
    #if canImport(UIKit)
      observers.append(
        nc.addObserver(
          forName: UIApplication.willEnterForegroundNotification, object: nil, queue: nil
        ) { _ in
          deliver(1, 0)  // EXACT_LIFE_FOREGROUND
        }
      )
      observers.append(
        nc.addObserver(
          forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: nil
        ) { _ in
          deliver(2, 0)  // EXACT_LIFE_BACKGROUND
        }
      )
      observers.append(
        nc.addObserver(
          forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: nil
        ) { _ in
          deliver(3, 0)  // EXACT_LIFE_MEMORY_WARNING
        }
      )
    #elseif canImport(AppKit)
      observers.append(
        nc.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: nil)
        { _ in
          deliver(1, 0)  // EXACT_LIFE_FOREGROUND
        }
      )
      observers.append(
        nc.addObserver(forName: NSApplication.didResignActiveNotification, object: nil, queue: nil)
        { _ in
          deliver(2, 0)  // EXACT_LIFE_BACKGROUND
        }
      )
      let src = DispatchSource.makeMemoryPressureSource(
        eventMask: [.warning, .critical], queue: .global(qos: .utility))
      src.setEventHandler { deliver(3, 0) }
      src.resume()
      memorySource = src
    #endif
  }

  /// Requests brief background finish time (`UIApplication.beginBackgroundTask` on iOS with
  /// ~30 s OS budget and `TaskExpiring` warning; `ProcessInfo.beginActivity` on macOS).
  public func beginBackgroundTask(
    name: String,
    onExpiring: @escaping @Sendable (UInt64) -> Void
  ) -> (taskId: UInt64, remainingMs: UInt64?)? {
    lock.lock()
    nextTaskId += 1
    let id = nextTaskId
    lock.unlock()

    #if canImport(UIKit)
      var remainingMs: UInt64? = nil
      var uiId: UIBackgroundTaskIdentifier = .invalid
      let start = { [weak self] in
        uiId = UIApplication.shared.beginBackgroundTask(withName: name) { [weak self] in
          onExpiring(id)
          self?.endBackgroundTask(id)
        }
        let rem = UIApplication.shared.backgroundTimeRemaining
        if rem.isFinite && rem >= 0 && rem < 1e9 {
          remainingMs = UInt64(rem * 1000.0)
        }
      }
      if Thread.isMainThread {
        start()
      } else {
        DispatchQueue.main.sync(execute: start)
      }
      guard uiId != .invalid else { return nil }
      lock.lock()
      uiTasks[id] = uiId
      lock.unlock()
      return (id, remainingMs)
    #elseif canImport(AppKit)
      let token = ProcessInfo.processInfo.beginActivity(
        options: [.userInitiated, .suddenTerminationDisabled, .automaticTerminationDisabled],
        reason: name
      )
      lock.lock()
      activities[id] = token
      lock.unlock()
      return (id, nil)
    #else
      return (id, nil)
    #endif
  }

  public func endBackgroundTask(_ id: UInt64) {
    #if canImport(UIKit)
      lock.lock()
      let uiId = uiTasks.removeValue(forKey: id)
      lock.unlock()
      if let uiId, uiId != .invalid {
        DispatchQueue.main.async { UIApplication.shared.endBackgroundTask(uiId) }
      }
    #elseif canImport(AppKit)
      lock.lock()
      let token = activities.removeValue(forKey: id)
      lock.unlock()
      if let token {
        ProcessInfo.processInfo.endActivity(token)
      }
    #endif
  }

  /// Creates an `LAContext` configured with custom prompt words (`localizedReason`) for Keychain
  /// and Secure Enclave unlock policies.
  public static func makeAuthContext(prompt: String?) -> LAContext {
    let context = LAContext()
    if let prompt, !prompt.isEmpty {
      context.localizedReason = prompt
    }
    return context
  }

  /// Resolves the app's native folders (`Application Support`, `Caches`, `tmp`, optional App Group
  /// shared container, and bundled read-only `assets/` directory).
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

  /// Encodes a persistent security-scoped bookmark string for a user-picked URL.
  public static func bookmark(for url: URL) throws -> String {
    #if os(macOS)
      let data = try url.bookmarkData(
        options: [.withSecurityScope], includingResourceValuesForKeys: nil, relativeTo: nil)
    #else
      let data = try url.bookmarkData(
        options: [.minimalBookmark], includingResourceValuesForKeys: nil, relativeTo: nil)
    #endif
    return data.base64EncodedString()
  }

  /// Resolves a persisted bookmark, activates security-scoped access, and returns `(leaseId, path)`.
  public func openPicked(bookmark base64: String) throws -> (leaseId: UInt64, path: String) {
    guard let data = Data(base64Encoded: base64) else {
      throw NSError(
        domain: "ExactFiles", code: 1, userInfo: [NSLocalizedDescriptionKey: "invalid bookmark"])
    }
    var stale = false
    #if os(macOS)
      let url = try URL(
        resolvingBookmarkData: data, options: [.withSecurityScope], relativeTo: nil,
        bookmarkDataIsStale: &stale)
    #else
      let url = try URL(
        resolvingBookmarkData: data, options: [], relativeTo: nil, bookmarkDataIsStale: &stale)
    #endif
    _ = url.startAccessingSecurityScopedResource()
    lock.lock()
    nextLeaseId += 1
    let leaseId = nextLeaseId
    activeLeases[leaseId] = url
    lock.unlock()
    return (leaseId, url.path)
  }

  /// Releases security-scoped access for a previously opened picked file or folder.
  public func releasePicked(leaseId: UInt64) {
    lock.lock()
    let url = activeLeases.removeValue(forKey: leaseId)
    lock.unlock()
    url?.stopAccessingSecurityScopedResource()
  }

  public func stop() {
    let nc = NotificationCenter.default
    for obs in observers { nc.removeObserver(obs) }
    observers.removeAll()
    #if canImport(AppKit)
      memorySource?.cancel()
      memorySource = nil
    #endif
    lock.lock()
    let leases = activeLeases
    activeLeases.removeAll()
    #if canImport(UIKit)
      let tasks = uiTasks
      uiTasks.removeAll()
    #elseif canImport(AppKit)
      let acts = activities
      activities.removeAll()
    #endif
    lock.unlock()
    for (_, url) in leases { url.stopAccessingSecurityScopedResource() }
    #if canImport(UIKit)
      for (_, uiId) in tasks where uiId != .invalid {
        DispatchQueue.main.async { UIApplication.shared.endBackgroundTask(uiId) }
      }
    #elseif canImport(AppKit)
      for (_, token) in acts { ProcessInfo.processInfo.endActivity(token) }
    #endif
  }
}
