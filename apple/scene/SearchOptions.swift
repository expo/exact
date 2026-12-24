extension Snapshot {
  func searchOptions(_ id: UInt32) -> (titles: [String], selected: Int) {
    let options = children(id)
    let value = text(id)
    let selected = options.firstIndex { name($0).utf8.elementsEqual(value.utf8) } ?? 0
    return (options.map { text($0) }, selected)
  }

  func searchChoice(_ id: UInt32, _ generation: UInt32, _ index: Int) -> String? {
    guard acceptsTarget(id, generation: generation) else { return nil }
    let options = children(id)
    guard options.indices.contains(index) else { return nil }
    let value = name(options[index])
    return text(id).utf8.elementsEqual(value.utf8) ? nil : value
  }
}
