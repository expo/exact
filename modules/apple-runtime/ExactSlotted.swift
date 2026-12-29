import SwiftUI

/// A live Contract child. Place its view once and keep the same view on a move.
public struct ExactSlotted: Identifiable {
  public let id: UInt64
  public let view: ExactSlotView

  @_spi(Host) public init(id: UInt64, view: ExactSlotView) {
    self.id = id
    self.view = view
  }
}

@MainActor
open class ExactSlotInstance: ExactNativeInstance {
  @_spi(Host) public var slotState: AnyObject?
  open func slotChange(_ assigned: [ExactSlotted]) {}
}

/// Width goes to the session after layout. Until the reply, fitting returns the
/// last published height. Invalidating the intrinsic size requests another fit.
@MainActor
public final class ExactSlotView: ExactNativeView, ObservableObject {
  @_spi(Host) public var offer: ((CGFloat, Bool) -> Void)?
  @Published private var measured = CGSize.zero

  @_spi(Host) public func publish(_ size: CGSize) {
    guard measured != size else { return }
    measured = size
    invalidateIntrinsicContentSize()
    #if os(macOS)
      superview?.needsLayout = true
    #else
      superview?.setNeedsLayout()
    #endif
  }

  public override var intrinsicContentSize: CGSize { measured }

  private func fit(_ width: CGFloat, duringLayout: Bool = false) -> CGSize {
    guard width > 0, width.isFinite, width < CGFloat(Int32.max) / 64 else { return measured }
    offer?((width * 64).rounded() / 64, duringLayout)
    return CGSize(width: width, height: measured.height)
  }

  #if os(macOS)
    public override var isFlipped: Bool { true }
    public override var fittingSize: NSSize { fit(bounds.width) }
    public func sizeThatFits(_ size: CGSize) -> CGSize { fit(size.width) }
    public override func layout() {
      super.layout()
      _ = fit(bounds.width, duringLayout: true)
    }
  #else
    public override func sizeThatFits(_ size: CGSize) -> CGSize { fit(size.width) }
    public override func systemLayoutSizeFitting(
      _ targetSize: CGSize, withHorizontalFittingPriority horizontal: UILayoutPriority,
      verticalFittingPriority vertical: UILayoutPriority
    ) -> CGSize {
      fit(horizontal == .required ? targetSize.width : bounds.width)
    }
    public override func layoutSubviews() {
      super.layoutSubviews()
      _ = fit(bounds.width, duringLayout: true)
    }
  #endif
}

#if os(macOS)
  public struct ExactSlottedView: NSViewRepresentable {
    @ObservedObject private var view: ExactSlotView
    public init(_ child: ExactSlotted) { view = child.view }
    public func makeNSView(context: Context) -> ExactSlotView { view }
    public func updateNSView(_ view: ExactSlotView, context: Context) {}
    public func sizeThatFits(_ proposal: ProposedViewSize, nsView: ExactSlotView, context: Context)
      -> CGSize?
    {
      view.sizeThatFits(CGSize(width: proposal.width ?? 0, height: 0))
    }
  }
#else
  public struct ExactSlottedView: UIViewRepresentable {
    @ObservedObject private var view: ExactSlotView
    public init(_ child: ExactSlotted) { view = child.view }
    public func makeUIView(context: Context) -> ExactSlotView { view }
    public func updateUIView(_ view: ExactSlotView, context: Context) {}
    public func sizeThatFits(_ proposal: ProposedViewSize, uiView: ExactSlotView, context: Context)
      -> CGSize?
    {
      view.sizeThatFits(CGSize(width: proposal.width ?? 0, height: 0))
    }
  }
#endif
