import CoreText
import SwiftUI
import WatchKit

private func watchFont(_ size: CGFloat, _ weight: UInt32) -> CTFont {
  let base = CTFontCreateUIFontForLanguage(.system, size, nil)!
  guard weight != 0 && weight != 400 else { return base }
  let weights = [-0.8, -0.6, -0.4, 0, 0.23, 0.3, 0.4, 0.56, 0.62]
  let index = min(8, max(0, (Int(weight) + 50) / 100 - 1))
  let traits = [kCTFontWeightTrait: weights[index]]
  let descriptor = CTFontDescriptorCreateWithAttributes(
    [kCTFontTraitsAttribute: traits] as CFDictionary)
  return CTFontCreateCopyWithAttributes(base, size, nil, descriptor)
}

private func measureText(
  _ runs: UnsafePointer<ExactSceneMeasureRun>?, _ count: Int,
  _ paragraph: UnsafePointer<ExactSceneMeasureParagraph>?, _ bytes: UnsafePointer<UInt8>?,
  _ length: Int, _ width: Float, _ out: UnsafeMutablePointer<ExactSceneMetrics>?
) {
  guard count == 1, let first = runs?.pointee else { return }
  let arena = UnsafeBufferPointer(start: bytes, count: length)
  let range = Int(first.text_offset)..<Int(first.text_offset + first.text_count)
  let text = String(decoding: arena[range], as: UTF8.self)
  let font = watchFont(CGFloat(first.style.size), first.style.weight)
  let run = NSAttributedString(
    string: text, attributes: [.init(kCTFontAttributeName as String): font])
  let framesetter = CTFramesetterCreateWithAttributedString(run)
  let measured = CTFramesetterSuggestFrameSizeWithConstraints(
    framesetter, CFRange(), nil, CGSize(width: CGFloat(width), height: .greatestFiniteMagnitude),
    nil)
  let height = ceil(measured.height)
  out?.pointee = ExactSceneMetrics(
    width: Float(ceil(measured.width)), height: Float(height),
    baseline: Float(min(height, CTFontGetAscent(font))))
}

@MainActor
private final class WatchModel: ObservableObject {
  @Published private(set) var frame: WatchFrame?
  @Published private(set) var failure: String?
  private let driver = WatchDriver(
    plan: Bundle.main.bundleURL.appendingPathComponent("watch.plan"), measure: measureText)
  #if WATCH_MODULES
    private let modules = WatchModules()
  #endif
  private var turn: Task<Bool, Never>?
  private var wake: Task<Void, Never>?
  private var cues = WatchCues { cue in
    let haptic: WKHapticType =
      switch cue {
      case .click: .click
      case .success: .success
      case .notification: .notification
      case .failure: .failure
      }
    WKInterfaceDevice.current().play(haptic)
  }

  func setActive(_ active: Bool) {
    cues.active = active
    if active && frame != nil { post(.wake) }
  }

  func post(_ event: WatchEvent) {
    _ = enqueue { driver in (try await driver.send(event), true) }
  }

  // Samples wait their turn with presses and wakes, including the turn that retires a stream.
  private func enqueue(
    _ send: @escaping @MainActor (WatchDriver) async throws -> (WatchFrame?, Bool)
  ) -> Task<Bool, Never> {
    let next = Task { [weak self, previous = turn] in
      _ = await previous?.value
      guard let self, failure == nil else { return false }
      do {
        let (update, accepted) = try await send(driver)
        if let update { frame = update }
        follow(await driver.due())
        #if WATCH_SYNC
          if phone == nil { listen() }
          phone?.send()
        #endif
        return accepted
      } catch {
        failure = String(describing: error)
        #if WATCH_MODULES
          modules.close()
        #endif
        return false
      }
    }
    turn = next
    return next
  }

  /// The continuous clock counts the time that the watch sleeps, so an overdue wake comes at once.
  private func follow(_ due: WatchDue) {
    #if WATCH_MODULES
      modules.run(due.requests) { [weak self] reply in
        await self?.enqueue { driver in try await driver.reply(reply) }.value ?? false
      }
    #endif
    cues.add(due.haptics)
    wake?.cancel()
    wake = nil
    guard due.wait.isFinite else { return }
    wake = Task { [weak self] in
      try? await Task.sleep(for: .milliseconds(due.wait), clock: .continuous)
      if !Task.isCancelled { self?.post(.wake) }
    }
  }

  #if WATCH_SYNC
    private var phone: PhoneLink?

    /// The session opens first, so that a state has somewhere to land.
    private func listen() {
      guard Bundle.main.object(forInfoDictionaryKey: "WKCompanionAppBundleIdentifier") != nil
      else { return }
      guard let info = Bundle.main.infoDictionary, let app = info["ExactApp"] as? String,
        let send = info["ExactSend"] as? [String], let receive = info["ExactReceive"] as? [String]
      else { return }
      phone = PhoneLink(app: app, send: send, receive: receive)
      phone?.receive = { [weak self] states in self?.post(.state(states)) }
    }
  #endif
}

private struct WatchContent: View {
  @StateObject private var model = WatchModel()
  @Environment(\.scenePhase) private var phase
  @ScaledMetric(relativeTo: .body) private var bodySize: CGFloat = 17

  var body: some View {
    GeometryReader { geometry in
      let size = WatchSize(
        width: Float(geometry.size.width), height: Float(geometry.size.height),
        font: Float(bodySize))
      ZStack {
        if let failure = model.failure {
          ScrollView { Text(verbatim: failure) }
        } else if let frame = model.frame {
          ScrollView {
            ZStack(alignment: .topLeading) {
              ForEach(frame.items) { item in
                control(item)
                  .font(Font(watchFont(item.font, item.weight)))
                  .accessibilityLabel(Text(verbatim: item.name.isEmpty ? item.title : item.name))
                  .accessibilityHidden(item.hidden)
                  // watchOS sets a button's height and greatest width. Centre it in its box.
                  .frame(
                    width: item.frame.width, height: item.frame.height,
                    alignment: item.target == nil ? .leading : .center
                  )
                  .offset(x: item.frame.minX, y: item.frame.minY)
                  .zIndex(Double(item.rank))
              }
            }
            .frame(
              width: geometry.size.width, height: frame.items.map(\.frame.maxY).max() ?? 0,
              alignment: .topLeading)
          }
        } else {
          ProgressView()
        }
      }
      .onChange(of: size, initial: true) { _, next in
        if next.width > 0 && next.height > 0 { model.post(.size(next)) }
      }
      .onChange(of: phase, initial: true) { _, next in model.setActive(next == .active) }
      .onChange(of: model.frame?.ack.revision) {
        if let frame = model.frame { model.post(.shown(frame.ack)) }
      }
    }
  }

  @ViewBuilder
  private func control(_ item: WatchItem) -> some View {
    if let symbol = item.symbol {
      Image(systemName: symbol).resizable().scaledToFit()
    } else if let progress = item.progress {
      ProgressView(value: progress).progressViewStyle(.linear)
    } else if let target = item.target {
      Button {
        model.post(.press(target))
      } label: {
        label(item).frame(maxWidth: .infinity)
      }
      .disabled(!item.enabled)
    } else {
      label(item)
    }
  }

  private func label(_ item: WatchItem) -> Text {
    let text = Text(verbatim: item.title)
    guard let rgba = item.colour else { return text }
    return text.foregroundColor(
      Color(
        .sRGB, red: Double(rgba >> 24) / 255,
        green: Double(rgba >> 16 & 255) / 255, blue: Double(rgba >> 8 & 255) / 255,
        opacity: Double(rgba & 255) / 255))
  }
}

@main
struct WatchApp: App {
  var body: some Scene {
    WindowGroup { WatchContent() }
  }
}
