import SwiftUI

/// The size of a session's whole content, for a parent that lays the session out.
/// A question changes neither the session's size nor its state.
@MainActor public final class ExactSceneSurface: ObservableObject {
  #if os(macOS)
    public typealias SessionView = NSView
  #else
    public typealias SessionView = UIView
  #endif

  fileprivate let view: SessionView
  private let session: () -> UnsafeMutableRawPointer?
  private var answers: [(width: CGFloat, size: CGSize)] = []
  private var pending: CGFloat?
  @Published fileprivate var revision = 0

  /// `session` returns the pointer that `view` shows, or nil once it is freed.
  public init(view: SessionView, session: @escaping () -> UnsafeMutableRawPointer?) {
    self.view = view
    self.session = session
  }

  /// Call after applying each revision. Report font registrations to the session first
  /// with `exact_session_fonts_changed` so the revision includes the new metrics.
  public func settled() {
    let session = session()
    guard
      pending.flatMap({ fit($0, session) }) != nil
        || answers.contains(where: { fit($0.width, session) != $0.size })
    else { return }
    pending = nil
    answers = []
    revision &+= 1
  }

  /// Nil asks for the ideal size. Zero asks for the least width that holds the content.
  /// A positive proposal keeps its width. Return nil if the session or width is unavailable.
  public func measure(width: CGFloat?) -> CGSize? {
    let width = width ?? .infinity
    // Zero and infinity have their own meanings at the Float boundary.
    guard width == 0 || width == .infinity || (Float(width) > 0 && Float(width).isFinite) else {
      return nil
    }
    let session = session()
    if let index = answers.firstIndex(where: { $0.width == width }), session != nil {
      let hit = answers.remove(at: index)
      answers.append(hit)
      return hit.size
    }
    guard let size = fit(width, session) else {
      pending = width
      return nil
    }
    // Keep both intrinsic questions across a resize and bound the history of finite proposals.
    if answers.count == 8,
      let oldest = answers.firstIndex(where: { $0.width > 0 && $0.width.isFinite })
    {
      answers.remove(at: oldest)
    }
    answers.append((width, size))
    return size
  }

  private func fit(_ proposal: CGFloat, _ session: UnsafeMutableRawPointer?) -> CGSize? {
    guard let session else { return nil }
    #if os(macOS)
      let displayScale = view.window?.backingScaleFactor ?? 1
    #else
      let displayScale = view.traitCollection.displayScale
    #endif
    let scale = displayScale.isFinite ? max(1, displayScale) : 1
    func ask(_ width: CGFloat) -> CGFloat? {
      let answer = CGFloat(exact_session_measure(session, Float(width)))
      return answer.isFinite ? ceil(answer * scale) / scale : nil
    }
    var width = proposal
    if width == 0 || width == .infinity {
      guard let fitting = ask(width) else { return nil }
      width = fitting
    }
    // Zero requests the least width. Use one layout unit to ask for height at zero width.
    return ask(width == 0 ? 1.0 / 64 : width).map { CGSize(width: width, height: $0) }
  }
}

/// SwiftUI places the session's view through its normal layout pass.
@available(iOS 16, macOS 13, *)
public struct ExactSceneView: View {
  private let surface: ExactSceneSurface

  public init(surface: ExactSceneSurface) {
    self.surface = surface
  }

  public var body: some View {
    ScenePlacement(surface: surface).id(ObjectIdentifier(surface))
  }
}

#if os(macOS)
  @available(macOS 13, *)
  private struct ScenePlacement: NSViewRepresentable {
    @ObservedObject var surface: ExactSceneSurface

    func makeNSView(context: Context) -> NSView { surface.view }

    func updateNSView(_ nsView: NSView, context: Context) { _ = surface.revision }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSView, context: Context) -> CGSize? {
      surface.measure(width: proposal.width)
    }
  }
#else
  @available(iOS 16, *)
  private struct ScenePlacement: UIViewRepresentable {
    @ObservedObject var surface: ExactSceneSurface

    func makeUIView(context: Context) -> UIView { surface.view }

    func updateUIView(_ uiView: UIView, context: Context) { _ = surface.revision }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: UIView, context: Context) -> CGSize? {
      surface.measure(width: proposal.width)
    }
  }
#endif
