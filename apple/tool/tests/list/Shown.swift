// The driver controls publication, the queue turn releasing rest and the next successful take.
@MainActor func replay() {
  replaying = true
  var view = SessionView()
  let row = UIView(8)
  while let line = readLine() {
    let parts = line.split(separator: "|", omittingEmptySubsequences: false)
    let word = parts[0].split(separator: " ")
    func number(_ i: Int) -> CGFloat { CGFloat(Double(word[i])!) }
    if word[0] == "open" {
      view = SessionView()
      view.holding = true
      view.views[8] = row
      row.layer.position.y = 0
      answers.removeAll()
    }
    let scroll = view.views[7] as! UIScrollView
    let snapshot = view.snapshot!
    func mount() {
      let fields = parts[1].split(separator: " ")
      snapshot.wrappers.removeAll()
      for i in stride(from: 0, to: fields.count, by: 4) {
        snapshot.wrappers[UInt32(fields[i])!] = Snapshot.Node(
          generation: UInt32(fields[i + 1])!, y: Float(fields[i + 2])!,
          height: Float(fields[i + 3])!)
      }
    }
    switch word[0] {
    case "open":
      mount()
      scroll.subviews = [row]
      scroll.bounds.size.height = number(1)
      scroll.contentSize.height = number(2)
      scroll.contentOffset.y = number(3)
      print("scroll", mainAxis(scroll).offset, mainAxis(scroll).maximum, 1, 0)
    case "scene":
      snapshot.header.revision += 1
      snapshot.row =
        word.count == 3
        ? nil
        : ExactSceneScrollPlacement(
          sequence: UInt32(word[3])!, kind: UInt32(word[4])!, input_epoch: UInt32(word[5])!,
          run: UInt32(word[6])!, total: Float(word[7])!)
      if let incoming = snapshot.row {
        captureListPlacementsHook(view, Revision(scroll_placements: [incoming]))
      }
      mount()
      view.noteListPlacements([7])
      scroll.bounds.size.height = number(1)
      snapshot.size.height = number(2)
      scroll.contentSize = view.listSize(scroll, 7, snapshot.size)
      view.applyListPlacements(staging: true)
      view.applyListPlacements()
    case "begin":
      scroll.isDragging = true
      view.beginListGesture(scroll)
    case "move":
      scroll.contentOffset.y += number(1)
      view.boundListDrag(scroll)
    case "flush", "range", "lift":
      let axis = mainAxis(scroll)
      let input = view.listMovement(scroll, word[0] == "flush", word[0] == "lift")
      print("scroll", axis.offset, axis.maximum, input ? 1 : 0, 0)
      if word[0] == "lift" {
        scroll.isDragging = false
        view.resumeListPlacements(scroll)
      }
    case "queue": DispatchQueue.main.drain()
    case "empty": view.applyListPlacements(afterEmptyTake: true)
    default: fatalError(line)
    }
    print("frame", scroll.contentOffset.y, scroll.contentOffset.y - row.layer.position.y)
    fflush(nil)
  }
}
replay()
