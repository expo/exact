extension Snapshot {
  func searchOptions(_ id: UInt32) -> (titles: [String], enabled: [Bool], selected: Int) {
    let options = children(id)
    return (
      options.map { text($0) }, options.map(searchEnabled), searchIndex(options, text(id))
    )
  }

  private func searchEnabled(_ option: UInt32) -> Bool {
    (node(option)?.flags ?? 0) & SceneFlag.disabled == 0
  }

  private func searchIndex(_ options: [UInt32], _ value: String) -> Int {
    options.firstIndex { name($0).utf8.elementsEqual(value.utf8) } ?? 0
  }

  // A native selection is a proposal. The app can defer it or publish no change.
  func searchChoice(_ id: UInt32, _ generation: UInt32, _ index: Int, restore: (Int) -> Void)
    -> String?
  {
    let options = children(id)
    let current = text(id)
    restore(searchIndex(options, current))
    guard acceptsTarget(id, generation: generation), options.indices.contains(index),
      searchEnabled(options[index])
    else { return nil }
    let value = name(options[index])
    return current.utf8.elementsEqual(value.utf8) ? nil : value
  }
}
