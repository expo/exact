//! The colour of a page or a sheet behind its bars, for `Links.swift`.
use super::SwiftSource;
use std::fmt::Write;

/// Continue the surface of a dialog or a route through the sheet that shows it.
pub(super) fn emit_sheet_ground(out: &mut String, hooks: &super::SwiftHooks) {
    let sheets = hooks.window_host && hooks.modal_sheets;
    let routes = sheets || hooks.page_grounds;
    out.when(
        hooks.window_host && hooks.colour_scopes
            || hooks.appearance && routes && (hooks.page_grounds || hooks.chrome_badges),
        include_str!("../../../swift/BarInk.swift"),
    );
    return_if!(!hooks.appearance || !(routes || hooks.alerts));
    let paint = hooks.paint_layer();
    out.when(sheets, include_str!("../../../swift/SheetMaterial.swift"));
    out.when(
        sheets && !hooks.chrome_badges,
        r"extension SessionView {
  func chrome(_ id: UInt32) -> ExactSceneChrome? { snapshot?.row(id, .chrome) }
}
",
    );
    out.push_str(include_str!("../../../swift/FitSheet.swift"));
    out.push_str("@MainActor func paintFitSheet(_ host: SessionView, _ id: UInt32) {\n");
    if hooks.alerts {
        let _ = writeln!(
            out,
            r#"  if let content = host.dialogues.sheetContent(id), let root = host.views[id] {{
    return applyFitSheetGround(content, root.frame, host.{paint} ?? root.layer, traits: root.traitCollection)
  }}"#
        );
    }
    if routes {
        let base = super::swift(
            hooks.grouped_rows,
            "(entry.modal_group == 0 ? nil : groupedSheetGround(host, id)) ?? .systemBackground",
            ".systemBackground",
        );
        out.when(
            hooks.page_grounds,
            r"  // A direct child can supply the surface of its page.
  var id = id
  if host.entryByNode[id] == nil, let page = (host.snapshot?.parent(id)).flatMap(UInt32.init(exactly:)),
    let entry = host.entryByNode[page], entry.visit >> 63 == 1 || entry.modal_group == 0
  {
    id = page
  }
",
        );
        let _ = writeln!(
            out,
            r#"  guard let entry = groundEntry(host, id), let page = host.controllers[entry.visit],
    let content = page.viewIfLoaded
  else {{ return }}"#
        );
        out.when(
            hooks.page_grounds,
            "  let previous = content.backgroundColor\n",
        );
        let _ = writeln!(
            out,
            "  applyPageGround(content, routeGround(host, id), base: {base})"
        );
        out.when(
            hooks.page_grounds,
            r"  // A late paint or a colour scope can change after the stack has laid out.
  if previous != content.backgroundColor, let nav = host.navigation[entry.outlet],
    nav.topViewController === page, nav.transitionCoordinator == nil, host.viewportOutlet == entry.outlet
  {
    host.updateViewportGround()
  }
",
        );
        out.when(hooks.chrome_badges, "  host.refreshBarGround(page, id)\n");
    }
    out.push_str("}\n");
    return_if!(!routes);
    let glass = super::swift(
        sheets,
        "  if sheetMaterial(host, id) { return .clear }\n",
        "",
    );
    let (traits, scheme) = if hooks.colour_scopes {
        (
            "placed.0.traitCollection",
            r"  var traits: UITraitCollection?
  var at = Int64(id)
  while traits == nil, let node = UInt32(exactly: at) {
    let scope: ExactSceneColourScope? = scene.row(node, .colourscope)
    if let scope, scope.scheme != SceneScopeScheme.inherit.rawValue {
      traits = .init(userInterfaceStyle: scope.scheme == SceneScopeScheme.dark.rawValue ? .dark : .light)
    }
    at = scene.parent(node)
  }
",
        )
    } else {
        (
            "host.traitCollection",
            "  let traits: UITraitCollection? = nil\n",
        )
    };
    out.when(
        hooks.page_grounds,
        r"/// A child lies outside the stack’s cached path to its backing. Read its layer
/// after UIKit has applied the new opacity and colour scheme.
@MainActor func refreshPageSurfaces(_ host: SessionView, _ scene: Snapshot, _ touched: Set<UInt32>) {
  var pages = Set<UInt32>()
  for id in touched {
    // The page itself changes when its last child leaves.
    if host.entryByNode[id] != nil { pages.insert(id) }
    guard let parent = UInt32(exactly: scene.parent(id)), host.entryByNode[parent] != nil,
      let node = scene.node(id),
      node.kind == SceneKind.box.rawValue || node.kind == SceneKind.scroll.rawValue
    else { continue }
    pages.insert(parent)
  }
  var layout = false
  for page in pages {
    guard let entry = host.entryByNode[page], entry.modal_group == 0 else { continue }
    if host.splitColumnCount(entry.outlet) > 1 {
      paintFitSheet(host, page)
    } else {
      host.navigationAncestors[entry.outlet] = nil
      layout = true
    }
  }
  if layout { host.layoutEntries() }
}
/// The colour of the page that a stack shows. The window has it where the stack ends at the safe area.
@MainActor func stackGround(_ host: SessionView) -> UIColor? {
  guard let outlet = host.viewportOutlet, let nav = host.navigation[outlet],
    nav.view.isDescendant(of: host),
    nav.view.convert(nav.view.bounds, to: host).insetBy(dx: -0.5, dy: -0.5).contains(host.bounds),
    // A page has its colour before a push places it.
    let fill = nav.topViewController?.viewIfLoaded?.backgroundColor,
    fill != .clear, fill != .systemBackground
  else { return nil }
  return fill
}
",
    );
    if hooks.page_grounds {
        let bar = super::swift(
            hooks.chrome_badges,
            r"    let nav = host.viewportOutlet.flatMap { host.navigation[$0] }
    let node = nav?.topViewController?.viewIfLoaded?.tag ?? 0
    if host.chrome(UInt32(clamping: node))?.mode == 4 { page = nil }
",
            "",
        );
        let _ = writeln!(
            out,
            r"/// Give the clock the contrast of a title. From iOS 27 UIKit does this for what is behind it.
@MainActor func syncClock(_ screen: ScreenController, _ host: SessionView, over ground: UIColor?) {{
  if #available(iOS 27.0, *) {{ return }}
  var page = ground
  // A bar at the top of the window has its own background behind the clock: an opaque one
  // always, and before iOS 26 any bar over a scrolled page.
  if host.convert(CGPoint.zero, to: nil).y <= 0 {{
    if #unavailable(iOS 26.0) {{ page = nil }}
{bar}  }}
  let traits = screen.traitCollection
  let hidden = page.flatMap {{ barInk($0, traits) }} != nil
  screen.clock =
    !hidden ? .default : traits.userInterfaceStyle == .dark ? .darkContent : .lightContent
}}"
        );
    }
    let grouped = super::swift(
        hooks.grouped_rows,
        "groupedColours(host, id, paint).0?.resolvedColor(with: traits ?? host.traitCollection).cgColor ?? ",
        "",
    );
    let child = super::swift(
        hooks.page_grounds,
        r"  guard entry.modal_group == 0, entry.visit >> 63 == 0, !area.isEmpty,
    placed.1.insetBy(dx: -0.5, dy: -0.5).contains(area),
    let scene = host.snapshot
  else { return nil }
  if let paint, paint.isHidden || paint.opacity < 1 || paint.mask != nil || paint.cornerRadius != 0 {
    return nil
  }
  // The scene measures children from their page, even before UIKit mounts them.
  let local = area.offsetBy(dx: -placed.1.minX, dy: -placed.1.minY)
  var surface: UIColor?
  for child in scene.children(id) {
    guard let node = scene.node(child),
      node.kind == SceneKind.box.rawValue || node.kind == SceneKind.scroll.rawValue,
      node.frame.insetBy(dx: -0.5, dy: -0.5).contains(local), !translucent(child)
    else { continue }
    let owner = host.views[child] ?? host.views[id] ?? placed.0
    guard let fill = pageGround(node.frame, layer(child), owner.traitCollection, in: local)
    else { continue }
    if surface != nil { return nil }
    surface = fill
  }
  return surface",
        "  return nil",
    );
    let _ = writeln!(
        out,
        r#"private func boxEdgeFace(_ view: some UIView) -> UIView {{ view }}
@MainActor func routeGround(_ host: SessionView, _ id: UInt32) -> UIColor? {{
  guard let entry = groundEntry(host, id) else {{ return nil }}
{glass}  // An empty split pane paints nothing itself.
  let id = entry.visit >> 63 == 1 ? host.snapshot?.children(id).first ?? id : id
  guard let placed = host.placement(id) else {{ return nil }}
  var area = host.entryContent(entry)
  if entry.modal_group != 0 && entry.presentation != ScenePresentation.fullscreen.rawValue {{
    // A sheet can be taller than its page, which starts below its bar in a covered window too.
    area = host.controllers[entry.visit]?.viewIfLoaded?.safeAreaLayoutGuide.layoutFrame ?? area
    area.size.height = 0
  }} else if area.isEmpty, let outlet = host.snapshot?.node(entry.outlet)?.frame {{
    area.size = outlet.size
  }}
  func layer(_ id: UInt32) -> CALayer? {{
    host.{paint} ?? host.views[id].map {{ boxEdgeFace($0).layer }} ?? comingPaint(host, id)
  }}
  func translucent(_ id: UInt32) -> Bool {{
    let effect: ExactSceneEffect? = host.snapshot?.row(id, .effect)
    return (effect?.opacity ?? 1) < 1
  }}
  guard !translucent(id) else {{ return nil }}
  let paint = layer(id)
  if let fill = pageGround(placed.1, paint, {traits}, in: area) {{ return fill }}
{child}
}}
/// The paint of a page that has no box yet. UIKit reads the colour of its title as it attaches it.
@MainActor private func comingPaint(_ host: SessionView, _ id: UInt32) -> CALayer? {{
  guard let scene = host.snapshot, let paint: ExactScenePaint = scene.row(id, .paint) else {{ return nil }}
{scheme}  let layer = CALayer()
  layer.backgroundColor = {grouped}host.packedColour(paint.background_light, paint.background_dark, in: traits).cgColor
  layer.cornerRadius = paintRadii(paint).reduce(0) {{ max($0, $1.0, $1.1) }}
  return layer
}}
@MainActor func groundEntry(_ host: SessionView, _ id: UInt32) -> ExactSceneEntry? {{
  guard let entry = host.entryByNode[id] else {{ return nil }}"#
    );
    out.when(
        hooks.page_grounds,
        r"  if entry.presentation == ScenePresentation.fullscreen.rawValue {
    // UIKit keeps the presenter behind an overlay across appearance changes.
    return needsFullscreenBackdrop(host, id) ? nil : entry
  }
  if entry.modal_group == 0 && entry.column != 3 {
    // UIKit's material shows through the page of a sidebar.
    let material = host.controllers[entry.visit]?.viewIfLoaded?.backgroundColor == .clear
    return material && host.splitColumnCount(entry.outlet) > 1 ? nil : entry
  }
",
    );
    if sheets {
        // The first page of a group says how UIKit presents it. The others are pushed in it.
        let fitted = super::window_hooks::fits_route(hooks, "host")
            .map_or(String::new(), |fits| format!(" || {fits}"));
        let _ = writeln!(
            out,
            r#"  guard entry.modal_group != 0,
    let root = host.snapshot?.entries.first(where: {{ $0.modal_group == entry.modal_group }}),
    root.presentation != ScenePresentation.fullscreen.rawValue,
    root.presentation != ScenePresentation.inspector.rawValue{fitted}
  else {{ return nil }}
  return entry"#
        );
    } else {
        out.push_str("  return nil\n");
    }
    out.push_str("}\n");
    out.when(
        hooks.chrome_badges,
        include_str!("../../../swift/SheetBar.swift"),
    );
}
