import UIKit

@MainActor private final class LinkContentPreview: UIViewController {
  var commit: (() -> Void)?

  func display(_ text: String) {
    let label = UILabel()
    label.text = text
    label.font = .preferredFont(forTextStyle: .body)
    label.numberOfLines = 0
    let size = label.sizeThatFits(CGSize(width: 300, height: CGFloat.greatestFiniteMagnitude))
    preferredContentSize = CGSize(width: ceil(size.width) + 32, height: ceil(size.height) + 32)
    view.backgroundColor = .systemBackground
    label.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(label)
    NSLayoutConstraint.activate([
      label.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      label.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
      label.topAnchor.constraint(equalTo: view.topAnchor, constant: 16),
      label.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -16),
    ])
  }
}

@MainActor func linkProviders(
  _ host: SessionView, _ link: LinkMenu, _ opening: LinkMenu.PreviewID,
  _ actions: @escaping LinkMenu.Provider
) -> LinkProviders {
  guard let scene = host.snapshot, (scene.row(link.id, .href) as ExactSceneHref?) != nil,
    let menu = link.source(host),
    let id = scene.children(menu.node).first(where: {
      let part: ExactSceneDialogPart? = scene.row($0, .dialogpart)
      return part?.preferred == 1
    }), let row = scene.node(id)
  else { return (actions, nil) }

  @MainActor func current(_ host: SessionView, _ link: LinkMenu) -> String? {
    guard let live = host.snapshot, opening.matches(link, live),
      let part: ExactSceneDialogPart = live.row(id, .dialogpart),
      part.owner == menu.node, part.part == 4, part.preferred == 1,
      live.parent(id) == Int64(menu.node), live.acceptsTarget(id, generation: row.generation),
      let node = live.node(id), node.flags & SceneFlag.disabled == 0,
      let child = live.children(id).first
    else { return nil }
    return live.text(child)
  }

  // UIKit may ask for either provider first, including while the aim is in flight.
  var waiting: [([UIMenuElement]) -> Void] = []
  var result: [UIMenuElement]?
  let once: LinkMenu.Provider = { complete in
    if let result { return complete(result) }
    waiting.append(complete)
    guard waiting.count == 1 else { return }
    actions { items in
      result = items
      let pending = waiting
      waiting.removeAll()
      for callback in pending { callback(items) }
    }
  }
  var committed = false
  return (
    once,
    { [weak host, weak link] in
      guard let host, let link, current(host, link) != nil else { return nil }
      let controller = LinkContentPreview()
      once { [weak host, weak link, weak controller] items in
        guard !items.isEmpty, let host, let link, let controller, let text = current(host, link)
        else { return }
        controller.display(text)
        controller.commit = { [weak host, weak link] in
          guard !committed, let host, let link, current(host, link) == text,
            let target = host.snapshot?.nativeTarget(id)
          else { return }
          committed = true
          host.nativeInput(target, .activate)
        }
      }
      return controller
    }
  )
}

extension SessionView {
  func contextMenuInteraction(
    _ interaction: UIContextMenuInteraction,
    willPerformPreviewActionForMenuWith configuration: UIContextMenuConfiguration,
    animator: UIContextMenuInteractionCommitAnimating
  ) {
    guard let link = interaction as? LinkMenu, let scene = snapshot,
      let opening = configuration.identifier as? LinkMenu.PreviewID, opening.matches(link, scene),
      let controller = animator.previewViewController as? LinkContentPreview
    else { return }
    controller.commit?()
  }
}
