import UIKit

@MainActor func timelinePort(_ session: SessionView, _ id: UInt32, _ horizontal: Bool)
  -> (border: CGFloat, leading: CGFloat, trailing: CGFloat)?
{
  guard let scroll = session.views[id] as? UIScrollView, !(scroll is UITextView) else { return nil }
  let credit = reorderCredit(session, id)
  return (
    scrollBorder(scroll), horizontal ? credit.left : credit.top,
    horizontal ? credit.right : credit.bottom
  )
}

private func scrollBorder<T>(_: T?) -> CGFloat { 0 }
