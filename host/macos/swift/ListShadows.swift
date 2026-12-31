/// Outer shadows are padded siblings. Move the pivot into each sibling’s
/// coordinates after placement, including a shadow added during the swing.
@MainActor func syncMacListShadows(_ host: SessionView, _ snapshot: Snapshot, _ ids: [UInt32]) {
  let key = "exact.transform"
  for id in ids {
    let carriers = appOuterShadowCarriers(host, id)
    guard !carriers.isEmpty, let face = host.views[id]?.layer else { continue }
    let row: ExactSceneTransform? = snapshot.row(id, .transform)
    for carrier in carriers {
      guard let shadow = carrier.layer else { continue }
      guard let row, row.transitions & 256 != 0, row.has_list != 0 else {
        clearMacList(shadow)
        shadow.removeAnimation(forKey: key)
        continue
      }
      let pad = (shadow.bounds.width - face.bounds.width) / 2
      func padded(_ m: CATransform3D) -> CATransform3D {
        CATransform3DConcat(
          CATransform3DTranslate(m, -pad, -pad, 0), CATransform3DMakeTranslation(pad, pad, 0))
      }
      holdMacList(shadow, padded(face.transform))
      guard let copy = face.animation(forKey: key)?.copy() as? CAKeyframeAnimation else {
        shadow.removeAnimation(forKey: key)
        continue
      }
      copy.delegate = nil
      copy.values = (copy.values as? [NSValue])?.map {
        NSValue(caTransform3D: padded($0.caTransform3DValue))
      }
      shadow.add(copy, forKey: key)
    }
  }
}
