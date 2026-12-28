import ExactAppModules
import UIKit

final class FolderOutline: LocalOutline_FolderOutline {
  private let list = UICollectionView(
    frame: .zero,
    collectionViewLayout: UICollectionViewCompositionalLayout.list(
      using: .init(appearance: .sidebar)))
  private var rows: [String: FolderRow] = [:]
  override var view: UIView { list }

  private lazy var data = makeDataSource()

  private func makeDataSource() -> UICollectionViewDiffableDataSource<Int, String> {
    let cell = UICollectionView.CellRegistration<UICollectionViewListCell, FolderRow> {
      [weak self] cell, _, row in
      var label = cell.defaultContentConfiguration()
      label.text = row.folder.name
      cell.contentConfiguration = label
      let id = row.folder.id
      cell.accessories =
        row.children.isEmpty
        ? []
        : [
          .outlineDisclosure { [weak self] in
            guard let self, self.rows[id]?.children.isEmpty == false else { return }
            try? self.emitToggled(id)
          }
        ]
    }
    let data = UICollectionViewDiffableDataSource<Int, String>(collectionView: list) {
      [weak self] list, path, id in
      guard let row = self?.rows[id] else { return nil }
      return list.dequeueConfiguredReusableCell(using: cell, for: path, item: row)
    }
    list.allowsSelection = false
    return data
  }

  override func update(_ props: Props) throws {
    let roots = try FolderRow.roots(props)
    let expanded = Set(props.expanded)
    var section = NSDiffableDataSourceSectionSnapshot<String>()
    var changed: [String] = []
    let previous = rows
    rows.removeAll(keepingCapacity: true)
    func append(_ row: FolderRow, to parent: String?) {
      let id = row.folder.id
      rows[id] = row
      if let old = previous[id],
        old.folder.name != row.folder.name || old.children.isEmpty != row.children.isEmpty
      {
        changed.append(id)
      }
      section.append([id], to: parent)
      for child in row.children { append(child, to: id) }
      if !row.children.isEmpty && expanded.contains(id) { section.expand([id]) }
    }
    for root in roots { append(root, to: nil) }
    data.apply(section, to: 0, animatingDifferences: false)
    if !changed.isEmpty {
      var snapshot = data.snapshot()
      snapshot.reconfigureItems(changed.filter { snapshot.indexOfItem($0) != nil })
      data.apply(snapshot, animatingDifferences: false)
    }
  }

  override func destroy() {
    rows.removeAll()
    list.dataSource = nil
  }
}
