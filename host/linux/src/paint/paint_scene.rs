use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Facts<'a> {
    pub meta: Option<&'a TerminalNodeMeta>,
    pub fill: Option<&'a Paint>,
    pub clip: Option<&'a ClipRect>,
    pub authored: bool,
    pub ink: bool,
}

// Mount order and paint order can run in opposite directions.
// Bound scratch space by the number of live nodes, even after a long session.
pub(super) struct Index<'a>(u32, Vec<Facts<'a>>);

impl<'a> Index<'a> {
    pub(super) fn get(&self, key: u32) -> Option<&Facts<'a>> {
        self.1.get(key.wrapping_sub(self.0) as usize)
    }
}

fn facts<'a>(view: &View<'a>, id: u32) -> Index<'a> {
    let scene = view.snapshot;
    let count = scene.node_count();
    if count < 256 || view.companion.nodes.len() < count / 4 {
        return Index(0, Vec::new());
    }
    // Replacing a list can put the whole new batch above the live count.
    // Slide the same bounded interval to the newest companion entries.
    let base = if id as usize > count {
        view.companion
            .nodes
            .last_key_value()
            .map_or(0, |(&last, _)| last.saturating_sub(count as u32))
    } else {
        0
    };
    let mut rows = vec![Facts::default(); count + 1];
    for (&key, value) in &view.companion.nodes {
        if let Some(row) = rows.get_mut(key.wrapping_sub(base) as usize) {
            row.meta = Some(value);
        }
    }
    for (fill, _) in scene.rows::<Paint>().values() {
        if let Some(row) = rows.get_mut(fill.node.wrapping_sub(base) as usize) {
            row.fill = Some(fill);
        }
    }
    for (clip, _) in scene.rows::<ClipRect>().values() {
        if let Some(row) = rows.get_mut(clip.node.wrapping_sub(base) as usize) {
            row.clip = Some(clip);
        }
    }
    for (a, _) in scene.rows::<Authored>().values() {
        if let Some(row) = rows.get_mut(a.node.wrapping_sub(base) as usize) {
            row.authored = true;
        }
    }
    for (ink, _) in scene.rows::<TextColour>().values() {
        if let Some(row) = rows.get_mut(ink.node.wrapping_sub(base) as usize) {
            row.ink = true;
        }
    }
    Index(base, rows)
}

/// Tells a delegate that shows the boxes itself which come next.
fn lift<const HARDWARE: bool>(
    frame: &mut Frame,
    boxes: &[(u32, (f32, f32))],
    batch: &mut Option<&mut Vec<Quad>>,
    native: &mut impl Native,
) {
    if native.composes() {
        finish::<HARDWARE>(frame, batch, native);
        native.lift(frame, boxes);
    }
}

pub(crate) fn paint_with<const HARDWARE: bool>(
    view: &View<'_>,
    sampling: crate::frame::Sampling,
    navigation: &Navigation,
    palette: Palette,
    mut base: Option<Frame>,
    pixels: Vec<u32>,
    native: &mut impl Native,
    mut batch: Option<&mut Vec<Quad>>,
    effect: &impl Fn(u32) -> Effect,
    previous: Option<&Painted>,
    presentation: Option<Surface>,
) -> Painted {
    let bounds = Rect::new(0, 0, view.size.0 as i32, view.size.1 as i32);
    let surface = native.grid().rect(bounds);
    let mut frame = Frame {
        width: surface.w as u32,
        height: surface.h as u32,
        pixels,
        #[cfg(feature = "drawn-tiles")]
        drawn: Default::default(),
    };
    let full = base.is_none();
    if let Some(quads) = &mut batch {
        quads.clear();
        // A fallback to pixels replays this ground before the other fills.
        if !native.records() && (palette.dark || palette.contrast().is_some()) {
            quads.push(Quad {
                rect: surface,
                clip: surface,
                radius: 0,
                glyph: None,
                rgba: palette.canvas(),
            });
        }
    }
    if batch.is_none() || native.records() {
        match base.take() {
            Some(base) => frame = base,
            None => ground(&mut frame, palette.ground()),
        }
    }
    let spare = previous.and_then(|old| old.rows.as_ref());
    let controls = spare.map(|run| std::mem::take(&mut *run.spare.lock().unwrap()));
    let menus = || view.menus.into_iter().flat_map(|m| m.layers());
    let named = menus().filter_map(|m| view.companion.anchor(m.root.node));
    let mut out = Painted {
        frame,
        controls: controls.unwrap_or_default(),
        #[cfg(feature = "toggles")]
        labels: Vec::new(),
        scrollers: Vec::new(),
        #[cfg(feature = "poses")]
        posed: Vec::new(),
        #[cfg(feature = "pointing")]
        hovers: Vec::new(),
        #[cfg(feature = "pointer-events")]
        pointers: Vec::new(),
        #[cfg(feature = "places")]
        places: Vec::new(),
        anchors: named
            .map(|b| (b, Rect::default(), Rect::default()))
            .collect(),
        #[cfg(feature = "native-fields")]
        covers: None,
        #[cfg(feature = "pages")]
        pages: Vec::new(),
        #[cfg(feature = "desktop-video")]
        video: None,
        #[cfg(feature = "dialogs")]
        card: None,
        visited: 0,
        rows: None,
    };
    let whole = Inherited {
        sampling,
        palette,
        surface: presentation,
        moving: native.composes(),
        #[cfg(feature = "poses")]
        posed: false,
        origin: (0.0, 0.0),
        #[cfg(feature = "pointing")]
        edges: (None, 0.0),
        clip: Clip::to(bounds),
        ink: None,
        alpha: 255,
    };
    let scene = view.snapshot;
    // A covered page or a retained scroll can leave almost the whole scene unvisited.
    // Delay the index until the walk has reached enough nodes to pay for it.
    let index = std::cell::OnceCell::new();
    let after = (scene.node_count() / 8).max(128);
    let mut visited = 0;
    let mut fills = scene.rows::<Paint>().iter().peekable();
    let sample = &mut |id: u32| {
        visited += 1;
        if visited == after {
            index.get_or_init(|| facts(view, id));
        }
        if let Some(row) = index.get().and_then(|rows| rows.get(id)) {
            return (effect(id), row.fill);
        }
        // Leave a mismatched row for a later node in the walk.
        let paint = fills
            .next_if(|(&key, _)| key == u64::from(id))
            .map(|(_, row)| row)
            .or_else(|| scene.row::<Paint>(id));
        (effect(id), paint.map(|r| &r.0))
    };
    lift::<HARDWARE>(&mut out.frame, &[], &mut batch, native);
    for &root in scene.roots() {
        node::<HARDWARE>(
            view, &mut out, root, whole, false, navigation, native, &mut batch, &index, sample,
            previous,
        );
    }
    let dialogs = open_dialogs(view.companion).map(|id| (id, None));
    let menus = menus().map(|m| (m.root.node, Some(m)));
    for (id, menu) in dialogs.chain(menus) {
        let Some(item) = scene.item(id) else {
            if menu.is_some() {
                break;
            }
            continue;
        };
        let record = item.node;
        let (x, y) = if let Some(menu) = menu {
            let opener = menu.opener.node;
            let button = || out.controls.iter().find(|c| c.node == opener);
            let asked = menu.anchor.map(|[x, y, w, h]| Rect::new(x, y, w, h));
            let named = view.companion.anchor(id);
            let named = named.and_then(|named| out.anchors.iter().find(|b| b.0 == named));
            let asked = asked.or(named.filter(|b| !b.2.is_empty()).map(|b| b.1));
            let r = match asked.or_else(|| Some(button()?.rect)) {
                Some(anchor) => anchor,
                // A menu lifted above a folded pane keeps its projected anchor.
                None if scene.parent(id).is_none() && scene.navigation_covered(opener) => {
                    let Some((x, y, w, h)) = scene.window_frame(opener) else {
                        break;
                    };
                    Rect::snap(x, y, w, h)
                }
                None => break,
            };
            let size = [record.width.round() as i32, record.height.round() as i32];
            let (x, y) = menu.place([r.x, r.y, r.w, r.h], size, view.size);
            (x as f32, y as f32)
        } else {
            // An open dialog takes input, dims the frame and centres its box.
            out.controls.clear();
            #[cfg(feature = "toggles")]
            out.labels.clear();
            out.scrollers.clear();
            #[cfg(feature = "poses")]
            out.posed.clear();
            #[cfg(feature = "pointing")]
            out.hovers.clear();
            #[cfg(feature = "pointer-events")]
            out.pointers.clear();
            #[cfg(feature = "places")]
            out.places.clear();
            finish::<HARDWARE>(&mut out.frame, &mut batch, native);
            let own = palette.at(scene, view.companion, Some(id));
            let veil = veil(view, id, own, |radius| {
                native.blur_backdrop(&mut out.frame, radius);
            });
            if veil.is_none() || !native.veils() {
                let wash = veil.unwrap_or(SCRIM);
                out.frame.fill(surface, SQUARE, Clip::to(surface), wash);
            }
            #[cfg(feature = "pages")]
            pages::retire(&mut out.pages);
            #[cfg(feature = "desktop-video")]
            if let Some(video) = &mut out.video {
                video.covered = true;
            }
            #[cfg(feature = "dialogs")]
            {
                let parts =
                    card::draw::<HARDWARE>(view, &mut out, &record, own, &mut batch, native);
                lift::<HARDWARE>(&mut out.frame, &parts, &mut batch, native);
                for (id, (x, y)) in parts {
                    let at = scene.item(id).map_or((0., 0.), |i| (i.node.x, i.node.y));
                    let from = Inherited {
                        palette: palette.at(scene, view.companion, scene.parent(id)),
                        origin: (x - at.0, y - at.1),
                        ..whole
                    };
                    node::<HARDWARE>(
                        view, &mut out, id, from, true, navigation, native, &mut batch, &index,
                        sample, None,
                    );
                }
                continue;
            }
            #[cfg(not(feature = "dialogs"))]
            {
                let centre =
                    |side: u32, length: f32| ((side as f32 - length) / 2.0).max(0.0).round();
                (
                    centre(view.size.0, record.width),
                    centre(view.size.1, record.height),
                )
            }
        };
        lift::<HARDWARE>(&mut out.frame, &[(id, (x, y))], &mut batch, native);
        let from = Inherited {
            palette: palette.at(scene, view.companion, scene.parent(id)),
            origin: (x - record.x, y - record.y),
            ..whole
        };
        node::<HARDWARE>(
            view, &mut out, id, from, true, navigation, native, &mut batch, &index, sample, None,
        );
    }
    if native.records() {
        finish::<HARDWARE>(&mut out.frame, &mut batch, native);
    } else if let Some(quads) = batch {
        if HARDWARE && (!quads.is_empty() || native.pending()) {
            // The device clears its own target. A previous CPU frame can retire.
            out.frame.pixels = Vec::new();
        } else if let Some(base) = base.take() {
            out.frame = base;
        } else {
            ground(&mut out.frame, palette.ground());
        }
    }
    if full && !out.frame.pixels.is_empty() {
        out.frame.materialize();
    }
    out
}
