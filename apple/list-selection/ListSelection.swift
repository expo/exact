import UIKit

@MainActor func syncListSelection(
  _ host: SessionView, _ touched: Set<UInt32>, _ ancestors: Set<UInt32>
) {
  guard let scene = host.snapshot else { return }
  for id in touched.union(ancestors) {
    guard let scroll = host.views[id] as? UIScrollView else { continue }
    let current = scroll.gestureRecognizers?.first { $0 is SelectionPan } as? SelectionPan
    guard host.accessState(id) & SceneState.boundList != 0 else {
      current?.detach(scroll)
      continue
    }
    let pan = current ?? SelectionPan(scroll)
    pan.update(host, scene, id, scroll)
  }
}

/// The scroll view keeps its own content offset. Each cell presents only the
/// leading accessory, leaving the authored row and its accessibility element intact.
private final class SelectionPan: UIPanGestureRecognizer {
  struct Row {
    let id: UInt32
    let generation: UInt32
    let frame: CGRect
    let selected: Bool
  }

  private var rows: [Row] = []
  private var cells: [UICollectionViewListCell] = []
  private var drag: (y: CGFloat, selecting: Bool)?
  private let originalLimit: Int

  init(_ scroll: UIScrollView) {
    originalLimit = scroll.panGestureRecognizer.maximumNumberOfTouches
    super.init(target: nil, action: nil)
    minimumNumberOfTouches = 2
    maximumNumberOfTouches = 2
    addTarget(self, action: #selector(pan))
    scroll.panGestureRecognizer.maximumNumberOfTouches = 1
    scroll.addGestureRecognizer(self)
  }

  func detach(_ scroll: UIScrollView) {
    for cell in cells { cell.removeFromSuperview() }
    scroll.panGestureRecognizer.maximumNumberOfTouches = originalLimit
    scroll.removeGestureRecognizer(self)
  }

  func update(_ host: SessionView, _ scene: Snapshot, _ list: UInt32, _ scroll: UIScrollView) {
    rows.removeAll(keepingCapacity: true)
    var count = 0
    for wrapper in scene.children(list) {
      guard let id = scene.firstChild(wrapper), let node = scene.node(id),
        let frame = scene.node(wrapper)?.frame,
        frame.height > 0
      else { continue }
      let state = host.accessState(id)
      let row = Row(
        id: id, generation: node.generation, frame: frame,
        selected: state & SceneState.selected != 0)
      rows.append(row)
      guard state & SceneState.selectionMode != 0 else { continue }
      if count == cells.count {
        let cell = UICollectionViewListCell(frame: .zero)
        cell.accessories = [.multiselect(displayed: .always)]
        cell.backgroundConfiguration = .clear()
        cell.accessibilityElementsHidden = true
        cell.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tap)))
        scroll.addSubview(cell)
        cells.append(cell)
      }
      let cell = cells[count]
      cell.frame = CGRect(x: frame.minX, y: frame.minY, width: 44, height: frame.height)
      if cell.isSelected != row.selected { cell.isSelected = row.selected }
      count += 1
    }
    while cells.count > count { cells.removeLast().removeFromSuperview() }
  }

  @objc private func tap(_ gesture: UITapGestureRecognizer) {
    guard let host = (view as? UIScrollView)?.delegate as? SessionView,
      let row = rows.first(where: { $0.frame.contains(gesture.location(in: view)) })
    else { return }
    set(row, !row.selected, host)
  }

  @objc private func pan() {
    guard let host = (view as? UIScrollView)?.delegate as? SessionView else { return }
    let y = location(in: view).y
    switch state {
    case .began:
      let start = y - translation(in: view).y
      guard let row = rows.first(where: { $0.frame.minY <= start && start < $0.frame.maxY })
      else { return }
      drag = (start, !row.selected)
    case .changed, .ended:
      break
    default:
      drag = nil
      return
    }
    guard let (last, selecting) = drag else { return }
    drag = state == .ended ? nil : (y, selecting)
    // A fast sample can cross several rows. Visit every intersected frame in drag order.
    let crossed = rows.filter {
      $0.selected != selecting && $0.frame.maxY > min(last, y) && $0.frame.minY <= max(last, y)
    }
    for row in y < last ? crossed.reversed() : crossed { set(row, selecting, host) }
  }

  private func set(_ row: Row, _ selected: Bool, _ host: SessionView) {
    guard let scene = host.snapshot, !scene.inert(row.id),
      let node = scene.node(row.id), node.generation == row.generation,
      node.flags & SceneFlag.disabled == 0,
      let input = scene.nativeTarget(row.id)
    else { return }
    host.nativeInput(input, .controlchange, value: String(selected))
  }
}
