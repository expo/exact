import Dispatch
import ExactAppModules
import ExactModules
import Network
import dnssd

private let retry: DispatchTimeInterval = .seconds(1)

final class ExactLocalNetworkModule: ExactModule {
  private var searches: [ObjectIdentifier: (NearbySearch, AsyncStream<NearbyServices>.Continuation)] = [:]

  func nearbyServices(
    context _: CallContext, args: ExactLocalNetwork_NearbyServicesStreamInput
  ) -> AsyncStream<NearbyServices> {
    let pair = AsyncStream<NearbyServices>.makeStream(bufferingPolicy: .bufferingNewest(1))
    let search = NearbySearch(type: args.type) { pair.continuation.yield($0) }
    let id = ObjectIdentifier(search)
    searches[id] = (search, pair.continuation)
    pair.continuation.onTermination = { [weak self] _ in
      Task { @MainActor in self?.searches.removeValue(forKey: id)?.0.stop() }
    }
    search.start()
    return pair.stream
  }

  override func destroy() {
    for (search, reader) in searches.values {
      search.stop()
      reader.finish()
    }
    searches = [:]
  }
}

/// Follows the services of one type. Every system callback arrives on the main queue.
@MainActor final class NearbySearch {
  private let type: String
  private let answer: (NearbyServices) -> Void
  private let paths = NWPathMonitor()
  private var browser: NWBrowser?
  private var found: [String: Found] = [:]
  /// Known after the first path that the system reports.
  private var connected: Bool?
  private var denied = false
  private var stopped = false
  private var sent: NearbyServices?

  private struct Found {
    var txt: [NearbyServiceText]
    var place: (host: String, port: Int64)?
    var question: PlaceQuestion?
  }

  init(type: String, answer: @escaping (NearbyServices) -> Void) {
    self.type = type
    self.answer = answer
  }

  func start() {
    paths.pathUpdateHandler = { [weak self] path in
      let connected = path.availableInterfaces.contains { $0.type == .wifi || $0.type == .wiredEthernet }
      MainActor.assumeIsolated {
        self?.connected = connected
        self?.publish()
      }
    }
    paths.start(queue: .main)
    browse()
  }

  func stop() {
    stopped = true
    paths.cancel()
    browser?.cancel()
    browser = nil
    found = [:]
  }

  private func browse() {
    let browser = NWBrowser(for: .bonjourWithTXTRecord(type: type, domain: "local."), using: NWParameters())
    browser.stateUpdateHandler = { [weak self, weak browser] state in
      MainActor.assumeIsolated {
        guard let self, let browser, self.browser === browser else { return }
        self.changed(state)
      }
    }
    browser.browseResultsChangedHandler = { [weak self, weak browser] results, _ in
      MainActor.assumeIsolated {
        guard let self, let browser, self.browser === browser else { return }
        self.changed(results)
      }
    }
    self.browser = browser
    browser.start(queue: .main)
  }

  private func changed(_ state: NWBrowser.State) {
    if case .failed = state {
      // iOS ends the search of an app that was in the background.
      browser = nil
      DispatchQueue.main.asyncAfter(deadline: .now() + retry) { [weak self] in
        guard let self, !self.stopped else { return }
        self.browse()
      }
      return
    }
    denied = Self.refused(state)
    publish()
  }

  /// The system also refuses the search while it asks the person.
  static func refused(_ state: NWBrowser.State) -> Bool {
    guard case .waiting(.dns(let code)) = state else { return false }
    return code == kDNSServiceErr_PolicyDenied
  }

  private func changed(_ results: Set<NWBrowser.Result>) {
    var names: Set<String> = []
    for result in results {
      guard case .service(let name, _, _, _) = result.endpoint else { continue }
      names.insert(name)
      var txt: [NearbyServiceText] = []
      if case .bonjour(let record) = result.metadata {
        txt = record.dictionary.sorted { $0.key < $1.key }.map { NearbyServiceText(key: $0.key, value: $0.value) }
      }
      if let known = found[name], known.txt == txt { continue }
      found[name, default: Found(txt: txt)].txt = txt
      ask(name)
    }
    found = found.filter { names.contains($0.key) }
    publish()
  }

  /// A service that announces itself again can have moved.
  private func ask(_ name: String) {
    found[name]?.question = PlaceQuestion(name: name, type: type) { [weak self] host, port in
      self?.found[name]?.place = (host, port)
      self?.found[name]?.question = nil
      self?.publish()
    }
  }

  private func publish() {
    guard let connected else { return }
    let services = found.sorted { $0.key < $1.key }.compactMap { name, service in
      service.place.map { NearbyService(name: name, host: $0.host, port: $0.port, txt: service.txt) }
    }
    let next = NearbyServices(
      status: denied ? .denied : connected || !found.isEmpty ? .searching : .unavailable, services: services)
    if next != sent {
      sent = next
      answer(next)
    }
  }
}

/// Asks once where a service is. The answer is a `.local` name, which stays right when the address changes.
@MainActor private final class PlaceQuestion {
  private nonisolated(unsafe) var question: DNSServiceRef?
  private let answer: (String, Int64) -> Void

  init(name: String, type: String, answer: @escaping (String, Int64) -> Void) {
    self.answer = answer
    let reply: DNSServiceResolveReply = { _, _, _, error, _, host, port, _, _, context in
      guard error == kDNSServiceErr_NoError, let host, let context else { return }
      let name = String(cString: host)
      let port = Int64(UInt16(bigEndian: port))
      let question = Unmanaged<PlaceQuestion>.fromOpaque(context).takeUnretainedValue()
      MainActor.assumeIsolated {
        question.answer(name.hasSuffix(".") ? String(name.dropLast()) : name, port)
      }
    }
    let context = Unmanaged.passUnretained(self).toOpaque()
    guard DNSServiceResolve(&question, 0, 0, name, type, "local.", reply, context) == kDNSServiceErr_NoError
    else { return }
    DNSServiceSetDispatchQueue(question, .main)
  }

  deinit {
    if let question { DNSServiceRefDeallocate(question) }
  }
}
