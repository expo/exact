// Sidebar panes report their own size without a sheet or inspector hierarchy.
@MainActor
private struct RouteSource {
  private let sheets = SheetSource()

  enum Sample: Equatable {
    case sidebar
    case sheet(SheetSource.Sample)

    @MainActor func submit(
      _ session: UnsafeMutableRawPointer, _ id: ExactContentOwnerId,
      _ report: UnsafePointer<ExactOwnerSample>
    ) -> Int32 {
      switch self {
      case .sidebar: return exact_session_update_owner(session, id, report)
      case .sheet(let sample): return sample.submit(session, id, report)
      }
    }
  }

  func sample(_ content: AppRoutePane, _ host: SessionView, safe: NSEdgeInsets) -> Sample? {
    if content.splitOwner != nil && content.split == nil { return .sidebar }
    return sheets.sample(content, host, safe: safe).map(Sample.sheet)
  }

  func changed(_ pane: AppRoutePane, _ host: SessionView) {
    sheets.changed(pane, host)
  }
}
