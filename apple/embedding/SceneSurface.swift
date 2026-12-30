import SwiftUI

/// The size of a session's whole content, for a parent that lays the session out.
/// A question changes neither the session's size nor its state.
@MainActor public final class ExactSceneSurface: ObservableObject {
  fileprivate let view: UIView
  private let session: () -> UnsafeMutableRawPointer?
  private var answers: [(width: CGFloat?, size: CGSize?)] = []
  @Published fileprivate var revision = 0

  /// `session` returns the pointer that `view` shows, or nil once it is freed.
  public init(view: UIView, session: @escaping () -> UnsafeMutableRawPointer?) {
    self.view = view
    self.session = session
  }

  /// Call after applying each revision and after registering a font. Observers hear of it once,
  /// and only when an answer they were given no longer holds.
  public func settled() {
    guard answers.contains(where: { fit($0.width) != $0.size }) else { return }
    answers = []
    revision &+= 1
  }

  /// Nil asks for the ideal size. Zero asks for the least width that holds the content.
  /// Any other width is kept, and the answer is the height of the content at that width.
  public func measure(width: CGFloat?) -> CGSize? {
    if let known = answers.first(where: { $0.width == width }) { return known.size }
    let size = fit(width)
    // A parent that is being resized asks for a new width in every frame.
    if answers.count == 8 { answers.removeFirst() }
    answers.append((width, size))
    return size
  }

  private func fit(_ width: CGFloat?) -> CGSize? {
    guard let session = session() else { return nil }
    let scale = max(1, view.traitCollection.displayScale)
    func ask(_ width: CGFloat) -> CGFloat? {
      let answer = CGFloat(exact_session_measure(session, Float(width)))
      return answer.isNaN ? nil : ceil(answer * scale) / scale
    }
    var width = width ?? .infinity
    if width == 0 || width == .infinity {
      guard let fitting = ask(width), fitting > 0 else { return nil }
      width = fitting
    }
    return ask(width).map { CGSize(width: width, height: $0) }
  }
}

/// SwiftUI places the session's view through its normal UIView layout pass.
@available(iOS 16, *)
public struct ExactSceneView: View {
  private let surface: ExactSceneSurface

  public init(surface: ExactSceneSurface) {
    self.surface = surface
  }

  public var body: some View {
    ScenePlacement(surface: surface).id(ObjectIdentifier(surface))
  }
}

@available(iOS 16, *)
private struct ScenePlacement: UIViewRepresentable {
  @ObservedObject var surface: ExactSceneSurface

  func makeUIView(context: Context) -> UIView { surface.view }

  func updateUIView(_ uiView: UIView, context: Context) { _ = surface.revision }

  func sizeThatFits(_ proposal: ProposedViewSize, uiView: UIView, context: Context) -> CGSize? {
    surface.measure(width: proposal.width == .infinity ? nil : proposal.width)
  }
}
