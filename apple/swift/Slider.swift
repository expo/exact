import UIKit

final class SceneSlider: UISlider {
  private weak var host: SessionView?
  private var identity: (node: UInt32, generation: UInt32) = (0, 0)
  private var step: Float = 0
  private var lastValue: Float = 0
  private var dragStart: Float?

  override init(frame: CGRect) {
    super.init(frame: frame)
    addTarget(self, action: #selector(begin), for: .touchDown)
    addTarget(self, action: #selector(moved), for: .valueChanged)
    addTarget(
      self, action: #selector(finish), for: [.touchUpInside, .touchUpOutside, .touchCancel])
  }

  required init?(coder: NSCoder) { preconditionFailure("create sliders programmatically") }

  override func tintColorDidChange() {
    super.tintColorDidChange()
    minimumTrackTintColor = tintColor
  }

  override var accessibilityTraits: UIAccessibilityTraits {
    get { super.accessibilityTraits.union(.adjustable) }
    set { super.accessibilityTraits = newValue }
  }

  override var accessibilityValue: String? {
    get {
      // A drag or an accessibility adjustment can be ahead of the displayed revision.
      let id = identity.node
      if let scene = host?.snapshot, scene.node(id)?.generation == identity.generation,
        let form: ExactSceneFormControl = scene.row(id, .formcontrol), form.value == lastValue
      {
        let text = scene.text(id)
        if !text.isEmpty { return text }
      }
      return String(lastValue)
    }
    set { super.accessibilityValue = newValue }
  }

  func apply(_ host: SessionView, _ node: ExactSceneNode, _ form: ExactSceneFormControl) {
    self.host = host
    let enabled = node.flags & SceneFlag.disabled == 0 && host.snapshot?.inert(node.node) == false
    if !enabled || identity != (node.node, node.generation) { dragStart = nil }
    identity = (node.node, node.generation)
    isEnabled = enabled
    accessibilityLabel = host.snapshot?.name(node.node)
    minimumTrackTintColor = tintColor
    // While UIKit owns the thumb, an earlier input can still be coming back through the scene.
    guard dragStart == nil else { return }
    minimumValue = form.min
    maximumValue = form.max
    step = form.step
    value = form.value
    lastValue = value
  }

  private func send(_ event: SceneNativeEvent) {
    let id = identity.node
    guard isEnabled, let host, host.views[id] === self, let scene = host.snapshot,
      !scene.inert(id), let node = scene.node(id), node.generation == identity.generation,
      node.flags & SceneFlag.disabled == 0, let target = scene.nativeTarget(id)
    else { return }
    host.nativeInput(target, event, value: String(lastValue))
  }

  override func accessibilityIncrement() { adjust(1) }
  override func accessibilityDecrement() { adjust(-1) }
  private func adjust(_ direction: Float) {
    guard isEnabled else { return }
    value += direction * (step > 0 ? step : (maximumValue - minimumValue) / 10)
    moved()
  }

  @objc private func begin() { dragStart = lastValue }

  @objc private func moved() {
    if isTracking && dragStart == nil { begin() }
    if step > 0 {
      let ticks = ((value - minimumValue) / step).rounded()
      let snapped = minimumValue + ticks * step
      value = snapped > maximumValue.nextUp ? snapped - step : snapped
    }
    guard value != lastValue else { return }
    lastValue = value
    let discrete = dragStart == nil
    send(.controlinput)
    if discrete { send(.controlchange) }
  }

  @objc private func finish() {
    let start = dragStart
    dragStart = nil
    if let start, start != lastValue { send(.controlchange) }
  }
}

extension SessionView {
  func syncSliderFace(_ id: UInt32) {
    guard let slider = views[id] as? SceneSlider, let snapshot, let node = snapshot.node(id),
      let form: ExactSceneFormControl = snapshot.row(id, .formcontrol)
    else { return }
    slider.apply(self, node, form)
  }
}
