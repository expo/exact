import SwiftUI

/// A session whose entire content is a single unpadded, wrapping title.
@MainActor public final class ExactTitleSurface: ObservableObject {
  fileprivate let session: UIView
  private let sizing = UILabel()
  @Published private var snapshot: Title?

  private struct Title: Equatable {
    let text: NSAttributedString
    let lines: Int
    let mode: NSLineBreakMode
    let strategy: NSParagraphStyle.LineBreakStrategy
  }

  public init(session: UIView) {
    self.session = session
  }

  /// Publish the resolved label after applying a scene, including font changes.
  /// Pass nil when the scene removes the title.
  public func publish(_ label: UILabel?) {
    let next = label.map {
      Title(
        text: $0.attributedText?.copy() as? NSAttributedString ?? NSAttributedString(string: ""),
        lines: $0.numberOfLines, mode: $0.lineBreakMode, strategy: $0.lineBreakStrategy)
    }
    guard next != snapshot else { return }
    snapshot = next
    if let next {
      sizing.numberOfLines = next.lines
      sizing.lineBreakMode = next.mode
      sizing.lineBreakStrategy = next.strategy
    }
    sizing.attributedText = next?.text
  }

  /// Ask for the ideal size with nil or the height at a positive finite width.
  /// Returns nil until the first publication or for an unsupported proposal.
  public func measure(width: CGFloat?) -> CGSize? {
    guard snapshot != nil else { return nil }
    if let width, !width.isFinite || width <= 0 { return nil }
    let fit = sizing.sizeThatFits(
      CGSize(width: width ?? .greatestFiniteMagnitude, height: .greatestFiniteMagnitude))
    return CGSize(width: width ?? ceil(fit.width), height: fit.height)
  }
}

/// SwiftUI places the session through its normal UIView layout pass.
@available(iOS 16, *)
public struct ExactTitleView: View {
  private let surface: ExactTitleSurface

  public init(surface: ExactTitleSurface) {
    self.surface = surface
  }

  public var body: some View {
    TitlePlacement(surface: surface).id(ObjectIdentifier(surface))
  }
}

@available(iOS 16, *)
private struct TitlePlacement: UIViewRepresentable {
  @ObservedObject var surface: ExactTitleSurface

  func makeUIView(context: Context) -> UIView { surface.session }

  func updateUIView(_ uiView: UIView, context: Context) {}

  func sizeThatFits(_ proposal: ProposedViewSize, uiView: UIView, context: Context) -> CGSize? {
    surface.measure(width: proposal.width == .infinity ? nil : proposal.width)
  }
}
