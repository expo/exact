//! A vertical scroller's pinned depth (LLP 1123 D14, "The pinned depth"): how far up from its
//! reached scrollport's bottom edge pinned overlays cover the port across its laid-out width,
//! so a focused-editor reveal (D7, LLP 1116.008 D8) keeps clear of bars pinned over the scroller
//! without making them scroll insets at rest.

use super::area::{self, Holder, Space};
use super::scroll_terms::ScrollTerms;
use crate::arena::NodeArena;
use crate::generated::{
    BackgroundClip, Display, NodeType, Overflow, PositionType, PropId, StyleId, StyleProps,
    Visibility,
};
use crate::id::NodeFlags;
use crate::style::{ColorValue, Dimension};
use crate::Kernel;
use std::collections::HashMap;

/// A rectangle `[x0, y0, x1, y1]` in a common coordinate space.
type Rect = [f32; 4];

/// Pure translation and axis-aligned scale (`x' = sx * x + tx`, `y' = sy * y + ty`).
#[derive(Clone, Copy, Debug)]
struct AxisTransform {
    sx: f32,
    sy: f32,
    tx: f32,
    ty: f32,
}

impl AxisTransform {
    const IDENTITY: Self = Self {
        sx: 1.0,
        sy: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    fn compose(self, inner: Self) -> Self {
        Self {
            sx: self.sx * inner.sx,
            sy: self.sy * inner.sy,
            tx: self.sx * inner.tx + self.tx,
            ty: self.sy * inner.ty + self.ty,
        }
    }

    fn invert(self) -> Option<Self> {
        if self.sx.abs() <= 1e-6 || self.sy.abs() <= 1e-6 {
            return None;
        }
        Some(Self {
            sx: 1.0 / self.sx,
            sy: 1.0 / self.sy,
            tx: -self.tx / self.sx,
            ty: -self.ty / self.sy,
        })
    }

    fn map_rect(self, r: Rect) -> Option<Rect> {
        let (x0, x1) = (self.sx * r[0] + self.tx, self.sx * r[2] + self.tx);
        let (y0, y1) = (self.sy * r[1] + self.ty, self.sy * r[3] + self.ty);
        let (x0, x1) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        let (y0, y1) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        (x1 > x0 && y1 > y0 && x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite())
            .then_some([x0, y0, x1, y1])
    }
}

/// Whether a single surface paints a visible surface across its border box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaintKind {
    Empty,
    Visible,
    HostDependent,
}

/// The scroll containers inside a placement scope that translate a node's rendered box.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ScrollAttachment {
    /// True when `position: fixed` escapes to the document viewport outside every owner.
    fixed_to_viewport: bool,
    /// Kernel scroll containers inside `space.root`, outermost first, whose content scroll moves
    /// this node.
    scrollers: Vec<u32>,
}

impl ScrollAttachment {
    /// Whether every scroll offset that moves `self` also moves `port` by the same amount,
    /// while `port`'s own content offset leaves `self` in place.
    fn qualifies_for(&self, port_slot: u32, port: &ScrollAttachment) -> bool {
        if self.scrollers.contains(&port_slot) {
            return false;
        }
        if !self.fixed_to_viewport && port.fixed_to_viewport {
            return false;
        }
        self.scrollers.len() <= port.scrollers.len()
            && self
                .scrollers
                .iter()
                .zip(&port.scrollers)
                .all(|(a, b)| a == b)
    }

    /// Whether `self` stays in place while `enclosing` scrolls.
    fn fixed_against(&self, enclosing: u32) -> bool {
        !self.scrollers.contains(&enclosing)
    }
}

/// One painted surface contributing to an overlay's coverage in a port's local coordinates.
#[derive(Clone, Debug)]
struct SurfaceRect {
    /// Node slot of the painted surface (for re-mapping into enclosing ports).
    slot: u32,
    /// Inset from the surface's border box to its painted rectangle (`[top, right, bottom, left]`).
    paint_inset: [f32; 4],
    /// Clipped surface rectangle in the target port's local coordinates.
    rect: Rect,
    kind: PaintKind,
    attachment: ScrollAttachment,
}

/// A full-width covered strip `[top, bottom]` in its port's local coordinates and the scroll
/// attachments of the surfaces that covered it.
#[derive(Clone, Debug)]
struct Strip {
    top: f32,
    bottom: f32,
    /// Every surface that intersected a slice of this strip: used to check whether all covering
    /// paint stays fixed against an enclosing port.
    attachments: Vec<ScrollAttachment>,
}

/// Compute D14's pinned depth for the scroller `slot` in `space` with its already-computed `terms`.
/// Returns `None` for a horizontal-only scroller or where geometry the kernel lacks could change
/// which strips remain.
pub(super) fn pinned_depth(
    kernel: &Kernel,
    slot: u32,
    space: &Space,
    terms: &ScrollTerms,
) -> Option<f32> {
    let arena = &kernel.arena;
    if !space.placed() || !area::scroll_axes(arena, slot).1 {
        return None;
    }
    if arena.pinned_slots.is_empty() {
        return Some(0.0);
    }
    let holder = area::holder(arena, slot);
    let mut rank_cache: HashMap<u32, Vec<i64>> = HashMap::new();
    let port_geom = port_geometry(arena, slot, space, terms);
    if port_geom.laid_out[2] - port_geom.laid_out[0] <= 0.0 || port_geom.reached_height <= 0.0 {
        return Some(0.0);
    }
    let port_attach = scroll_attachment(arena, slot, space.root);
    let mut strips = compute_port_strips(
        kernel,
        slot,
        holder,
        space,
        &port_geom,
        &port_attach,
        &mut rank_cache,
    )?;
    if strips.is_empty() {
        return Some(0.0);
    }
    let tol = area::tolerance(arena);
    // Filter inner strips contained in an enclosing vertical port's strip whose covering surfaces
    // stay in place against that enclosing port as it scrolls (D14, "Measurement").
    // Compare by mapping each inner strip into the enclosing port's local coordinates.
    for &enc in &port_attach.scrollers {
        if !area::scroll_axes(arena, enc).1 {
            continue;
        }
        let any_fixed = strips
            .iter()
            .any(|st| st.attachments.iter().all(|a| a.fixed_against(enc)));
        if !any_fixed {
            continue;
        }
        let Some(enc_terms) = kernel.scroll_terms_without_pinned(enc, space) else {
            return None;
        };
        let enc_geom = port_geometry(arena, enc, space, &enc_terms);
        let enc_attach = scroll_attachment(arena, enc, space.root);
        let Some(enc_strips) = compute_port_strips(
            kernel,
            enc,
            holder,
            space,
            &enc_geom,
            &enc_attach,
            &mut rank_cache,
        ) else {
            return None;
        };
        let Some(rel_tf) = relative_transform(arena, slot, enc, space) else {
            // A non-axis-aligned transform separates the inner and enclosing ports, so no
            // enclosing strip can contain an inner strip as an axis-aligned rectangle.
            continue;
        };
        strips.retain(|st| {
            let all_fixed = st.attachments.iter().all(|a| a.fixed_against(enc));
            if !all_fixed {
                return true;
            }
            let Some(mapped) = rel_tf.map_rect([
                port_geom.laid_out[0],
                st.top,
                port_geom.laid_out[2],
                st.bottom,
            ]) else {
                return true;
            };
            !enc_strips
                .iter()
                .any(|es| es.top <= mapped[1] + tol && es.bottom >= mapped[3] - tol)
        });
        if strips.is_empty() {
            return Some(0.0);
        }
    }
    let highest_top = strips.iter().map(|st| st.top).fold(f32::INFINITY, f32::min);
    if !highest_top.is_finite() {
        return Some(0.0);
    }
    let depth = (port_geom.reached_bottom - highest_top).clamp(0.0, port_geom.reached_height);
    Some(depth)
}

struct PortGeom {
    /// Laid-out scrollport in port-local (`space` pre-transform) coordinates.
    laid_out: Rect,
    /// Qualifying anchor Y edges in port-local coordinates.
    anchors: Vec<f32>,
    /// Reached scrollport top in port-local coordinates.
    reached_top: f32,
    /// Reached scrollport bottom in port-local coordinates.
    reached_bottom: f32,
    /// Reached scrollport height in port-local coordinates.
    reached_height: f32,
}

fn port_geometry(arena: &NodeArena, slot: u32, space: &Space, terms: &ScrollTerms) -> PortGeom {
    let (sw, sh) = space.size;
    let edges = space.port_edges(arena, slot);
    let laid_out = [edges[3], edges[0], sw - edges[1], sh - edges[2]];
    let reached_top = laid_out[1] - terms.reach[0];
    let reached_bottom = laid_out[3] + terms.reach[2];
    let reached_height = (reached_bottom - reached_top).max(0.0);
    let mut anchors = Vec::with_capacity(2);
    anchors.push(laid_out[3]);
    if terms.keyboard[2] > 0.0 {
        let key_local = reached_bottom - terms.keyboard[2];
        if (key_local - laid_out[3]).abs() > 1e-3 {
            anchors.push(key_local);
        }
    }
    PortGeom {
        laid_out,
        anchors,
        reached_top,
        reached_bottom,
        reached_height,
    }
}

fn compute_port_strips(
    kernel: &Kernel,
    port_slot: u32,
    holder: Holder,
    space: &Space,
    port: &PortGeom,
    port_attach: &ScrollAttachment,
    rank_cache: &mut HashMap<u32, Vec<i64>>,
) -> Option<Vec<Strip>> {
    let arena = &kernel.arena;
    let mut surfaces: Vec<SurfaceRect> = Vec::new();
    let mut unknown_relative_scroll = false;
    let port_chain = cb_chain(arena, port_slot, space.root);

    for ov in arena.pinned_slots.iter() {
        if !qualifies_overlay(arena, ov, port_slot, holder, space, port_attach, rank_cache) {
            continue;
        }
        let ov_attach = scroll_attachment(arena, ov, space.root);
        let before = surfaces.len();
        collect_overlay_surfaces(
            arena,
            ov,
            port_slot,
            &port_chain,
            holder,
            space,
            &ov_attach,
            rank_cache,
            &mut surfaces,
        );
        if surfaces.len() == before {
            continue;
        }
        // If a scrollable enclosing port moves `port_slot` relative to `ov`, its unknown live
        // scroll offset can change whether `ov` covers `port_slot` unless `ov` is wholly handled
        // by that enclosing port's strip.
        if ov_attach != *port_attach {
            let relative_scrolls = enclosing_can_scroll(arena, holder, &ov_attach, port_attach);
            if relative_scrolls {
                unknown_relative_scroll = true;
            }
        }
    }

    if surfaces.is_empty() {
        return Some(Vec::new());
    }

    let tol = area::tolerance(arena);
    let visible_only: Vec<&SurfaceRect> = surfaces
        .iter()
        .filter(|s| s.kind == PaintKind::Visible)
        .collect();
    let with_host: Vec<&SurfaceRect> = surfaces.iter().collect();

    let mut out = Vec::new();
    for &anchor_y in &port.anchors {
        let lower = strip_for_edge(
            &visible_only,
            port.laid_out[0],
            port.laid_out[2],
            port.reached_top,
            anchor_y.min(port.reached_bottom),
            tol,
        );
        let upper = strip_for_edge(
            &with_host,
            port.laid_out[0],
            port.laid_out[2],
            port.reached_top,
            anchor_y.min(port.reached_bottom),
            tol,
        );
        match (lower, upper) {
            (None, None) => {}
            (Some(lo), Some(hi))
                if (lo.top - hi.top).abs() <= 1e-3 && (lo.bottom - hi.bottom).abs() <= 1e-3 =>
            {
                out.push(lo);
            }
            // A host-dependent surface could create or extend a strip: unavailable (D14).
            _ => return None,
        }
    }

    if unknown_relative_scroll {
        // When an enclosing port can scroll relative to a qualifying overlay, check whether
        // every surface that moves relative to `port_slot` is guaranteed contained in an
        // enclosing port's strip; otherwise the unknown scroll offset could change the strips.
        if !relative_surfaces_contained(
            kernel,
            holder,
            space,
            port_attach,
            &surfaces,
            tol,
            rank_cache,
        ) {
            return None;
        }
    }

    Some(out)
}

/// Whether every surface whose attachment differs from `port_attach` is wholly contained in a
/// strip of an enclosing kernel port against which it stays fixed.
fn relative_surfaces_contained(
    kernel: &Kernel,
    holder: Holder,
    space: &Space,
    port_attach: &ScrollAttachment,
    surfaces: &[SurfaceRect],
    tol: f32,
    rank_cache: &mut HashMap<u32, Vec<i64>>,
) -> bool {
    let arena = &kernel.arena;
    // Outside every owner, a fixed-to-viewport overlay moves relative to a scrolling document
    // whose host viewport strip the kernel cannot observe.
    if holder == Holder::Session
        && !port_attach.fixed_to_viewport
        && surfaces.iter().any(|s| s.attachment.fixed_to_viewport)
        && document_scrolls_vertically(arena)
    {
        return false;
    }
    let mut enc_cache: HashMap<u32, (Vec<u32>, Vec<(f32, f32)>)> = HashMap::new();
    for s in surfaces {
        if s.attachment == *port_attach {
            continue;
        }
        let differing: Vec<u32> = port_attach
            .scrollers
            .iter()
            .copied()
            .filter(|enc| s.attachment.fixed_against(*enc) && scroller_can_scroll(arena, *enc))
            .collect();
        for enc in differing {
            if !area::scroll_axes(arena, enc).1 {
                return false;
            }
            if !enc_cache.contains_key(&enc) {
                let Some(terms) = kernel.scroll_terms_without_pinned(enc, space) else {
                    return false;
                };
                let geom = port_geometry(arena, enc, space, &terms);
                let attach = scroll_attachment(arena, enc, space.root);
                let Some(strips) =
                    compute_port_strips(kernel, enc, holder, space, &geom, &attach, rank_cache)
                else {
                    return false;
                };
                let enc_chain = cb_chain(arena, enc, space.root);
                let mapped: Vec<(f32, f32)> = strips.iter().map(|es| (es.top, es.bottom)).collect();
                enc_cache.insert(enc, (enc_chain, mapped));
            }
            let (enc_chain, strips) = &enc_cache[&enc];
            let Some(rect_in_enc) =
                surface_rect_in_port(arena, s.slot, enc_chain, space, s.paint_inset)
            else {
                return false;
            };
            let covered = strips
                .iter()
                .any(|&(etop, ebot)| etop <= rect_in_enc[1] + tol && ebot >= rect_in_enc[3] - tol);
            if !covered {
                return false;
            }
        }
    }
    true
}

fn enclosing_can_scroll(
    arena: &NodeArena,
    holder: Holder,
    ov: &ScrollAttachment,
    port: &ScrollAttachment,
) -> bool {
    if holder == Holder::Session
        && ov.fixed_to_viewport
        && !port.fixed_to_viewport
        && document_scrolls_vertically(arena)
    {
        return true;
    }
    port.scrollers
        .iter()
        .any(|&enc| ov.fixed_against(enc) && scroller_can_scroll(arena, enc))
}

fn scroller_can_scroll(arena: &NodeArena, scroller: u32) -> bool {
    let range = crate::scroll_extent::scroll_ranges(arena, scroller);
    range.iter().any(|&r| r > 0.5)
}

fn document_scrolls_vertically(arena: &NodeArena) -> bool {
    arena
        .roots()
        .first()
        .is_some_and(|&root| crate::scroll_extent::scroll_max(arena, root, false) > 0.5)
}

/// Whether `ov` qualifies as a pinned overlay for `port_slot` (D14, "Qualification").
fn qualifies_overlay(
    arena: &NodeArena,
    ov: u32,
    port_slot: u32,
    holder: Holder,
    space: &Space,
    port_attach: &ScrollAttachment,
    rank_cache: &mut HashMap<u32, Vec<i64>>,
) -> bool {
    if ov == port_slot || arena.flags(ov).has(NodeFlags::HIDDEN) {
        return false;
    }
    if super::bar::edge(arena, ov).is_some() {
        return false;
    }
    if area::holder(arena, ov) != holder {
        return false;
    }
    let pos = crate::style::top_layer::layout_position(arena, ov);
    if !matches!(pos, PositionType::Absolute | PositionType::Fixed) {
        return false;
    }
    let eff = arena.effective_style(ov);
    let s = &*eff;
    if s.display == Display::None || s.opacity <= 0.0 {
        return false;
    }
    let env = super::owner::env_for(arena, ov, s);
    let bottom_set = s.bottom.resolve(&env) != Dimension::Auto;
    let top_auto = s.top.resolve(&env) == Dimension::Auto;
    if !bottom_set || !top_auto {
        return false;
    }
    let ov_attach = scroll_attachment(arena, ov, space.root);
    if !ov_attach.qualifies_for(port_slot, port_attach) {
        return false;
    }
    paints_above(arena, ov, port_slot, rank_cache)
}

/// Walk `ov`'s rendering subtree and append every visible or host-dependent surface that shares
/// `ov`'s scroll attachment, stays in `holder`, and paints above `port_slot`.
#[allow(clippy::too_many_arguments)]
fn collect_overlay_surfaces(
    arena: &NodeArena,
    slot: u32,
    port_slot: u32,
    port_chain: &[u32],
    holder: Holder,
    space: &Space,
    ov_attach: &ScrollAttachment,
    rank_cache: &mut HashMap<u32, Vec<i64>>,
    out: &mut Vec<SurfaceRect>,
) {
    if arena.flags(slot).has(NodeFlags::HIDDEN) || super::bar::edge(arena, slot).is_some() {
        return;
    }
    let eff = arena.effective_style(slot);
    if eff.display == Display::None || eff.opacity <= 0.0 {
        return;
    }
    drop(eff);
    if area::holder(arena, slot) != holder {
        return;
    }
    let attach = scroll_attachment(arena, slot, space.root);
    if attach == *ov_attach && paints_above(arena, slot, port_slot, rank_cache) {
        let (kind, paint_inset) = own_paint(arena, slot);
        if kind != PaintKind::Empty {
            if let Some(rect) = surface_rect_in_port(arena, slot, port_chain, space, paint_inset) {
                out.push(SurfaceRect {
                    slot,
                    paint_inset,
                    rect,
                    kind,
                    attachment: attach,
                });
            }
        }
    }
    for &child in arena.children(slot) {
        collect_overlay_surfaces(
            arena, child, port_slot, port_chain, holder, space, ov_attach, rank_cache, out,
        );
    }
}

/// Relative axis-aligned transform mapping `from_slot`'s local coordinates into `to_slot`'s local
/// coordinates, cancelling any transform on shared containing-block ancestors.
fn relative_transform(
    arena: &NodeArena,
    from_slot: u32,
    to_slot: u32,
    space: &Space,
) -> Option<AxisTransform> {
    let from_chain = cb_chain(arena, from_slot, space.root);
    let to_chain = cb_chain(arena, to_slot, space.root);
    let common = from_chain
        .iter()
        .zip(&to_chain)
        .take_while(|(a, b)| a == b)
        .count();
    let mut from_tf = AxisTransform::IDENTITY;
    for &node in &from_chain[common..] {
        let s = arena.effective_style(node);
        from_tf = from_tf.compose(node_axis_transform(arena, node, &s, space)?);
    }
    let mut to_tf = AxisTransform::IDENTITY;
    for &node in &to_chain[common..] {
        let s = arena.effective_style(node);
        to_tf = to_tf.compose(node_axis_transform(arena, node, &s, space)?);
    }
    Some(to_tf.invert()?.compose(from_tf))
}

/// Whether `s` has a non-rectangular clip (`clip-path` or `mask-image`).
fn has_non_rect_clip(s: &StyleProps) -> bool {
    (s.mask.has(StyleId::ClipPath) && s.rare.clip_path != Default::default())
        || (s.mask.has(StyleId::MaskImage) && s.rare.mask_image != Default::default())
}

/// Whether `node` clips overflow along either axis.
fn clips_overflow(arena: &NodeArena, node: u32) -> bool {
    let (ox, oy) = area::overflow(arena, node);
    ox != Overflow::Visible || oy != Overflow::Visible
}

/// Overflow clip rectangle of `node` in `node`'s own layout coordinates.
fn overflow_clip_rect(arena: &NodeArena, node: u32, space: &Space) -> Option<(Rect, bool)> {
    let (ox, oy) = area::overflow(arena, node);
    if ox == Overflow::Visible && oy == Overflow::Visible {
        return None;
    }
    let (sw, sh) = space.size;
    let edges = if area::scroll_view(arena, node) {
        space.port_edges(arena, node)
    } else {
        space.padding_edges(arena, node)
    };
    let mut c = [edges[3], edges[0], sw - edges[1], sh - edges[2]];
    let both = ox != Overflow::Visible && oy != Overflow::Visible;
    if ox == Overflow::Visible {
        c[0] = -1e9;
        c[2] = 1e9;
    }
    if oy == Overflow::Visible {
        c[1] = -1e9;
        c[3] = 1e9;
    }
    Some((c, both))
}

/// Whether `rect` enters any rounded corner quadrant of `node`'s clipping padding box `clip_rect`.
fn enters_rounded_corner(arena: &NodeArena, node: u32, rect: Rect, clip_rect: Rect) -> bool {
    let f = arena.frame(node);
    if f.width <= 0.0 || f.height <= 0.0 {
        return false;
    }
    let s = arena.effective_style(node);
    let env = super::owner::env_for(arena, node, &s);
    let bw = s.border_widths();
    let corner = |d: &Dimension| {
        (
            d.at_basis(&env, f.width).max(0.0),
            d.at_basis(&env, f.height).max(0.0),
        )
    };
    let (mut tl, mut tr, mut br, mut bl) = (
        corner(&s.border_radius_top_left),
        corner(&s.border_radius_top_right),
        corner(&s.border_radius_bottom_right),
        corner(&s.border_radius_bottom_left),
    );
    if tl.0 <= 1e-3 && tr.0 <= 1e-3 && br.0 <= 1e-3 && bl.0 <= 1e-3 {
        return false;
    }
    // CSS Backgrounds 3 §5.5 overlapping corner scaling.
    let mut scale = 1.0f32;
    for (sum, side) in [
        (tl.0 + tr.0, f.width),
        (bl.0 + br.0, f.width),
        (tl.1 + bl.1, f.height),
        (tr.1 + br.1, f.height),
    ] {
        if sum > side && sum > 0.0 {
            scale = scale.min(side / sum);
        }
    }
    for r in [&mut tl, &mut tr, &mut br, &mut bl] {
        r.0 *= scale;
        r.1 *= scale;
    }
    // Inner padding-box corner radii subtract the adjacent border widths.
    let (tlx, tly) = ((tl.0 - bw[3]).max(0.0), (tl.1 - bw[0]).max(0.0));
    let (trx, try_) = ((tr.0 - bw[1]).max(0.0), (tr.1 - bw[0]).max(0.0));
    let (brx, bry) = ((br.0 - bw[1]).max(0.0), (br.1 - bw[2]).max(0.0));
    let (blx, bly) = ((bl.0 - bw[3]).max(0.0), (bl.1 - bw[2]).max(0.0));
    (tlx > 1e-3
        && tly > 1e-3
        && rect[0] < clip_rect[0] + tlx - 1e-3
        && rect[1] < clip_rect[1] + tly - 1e-3)
        || (trx > 1e-3
            && try_ > 1e-3
            && rect[2] > clip_rect[2] - trx + 1e-3
            && rect[1] < clip_rect[1] + try_ - 1e-3)
        || (brx > 1e-3
            && bry > 1e-3
            && rect[2] > clip_rect[2] - brx + 1e-3
            && rect[3] > clip_rect[3] - bry + 1e-3)
        || (blx > 1e-3
            && bly > 1e-3
            && rect[0] < clip_rect[0] + blx - 1e-3
            && rect[3] > clip_rect[3] - bly + 1e-3)
}

/// Map `src`'s painted rectangle into the target port's local coordinates (`dst_chain.last()`),
/// cancelling shared ancestor transforms and applying the effective rendering clips of both `src`
/// and the port. Returns `None` when a relative transform or clip cannot be represented as a
/// rectangle or clips the surface empty.
fn surface_rect_in_port(
    arena: &NodeArena,
    src: u32,
    dst_chain: &[u32],
    space: &Space,
    paint_inset: [f32; 4],
) -> Option<Rect> {
    let f = arena.frame(src);
    if f.width <= 0.0 || f.height <= 0.0 {
        return None;
    }
    let r0 = [
        f.x + space.origin.0 + paint_inset[3],
        f.y + space.origin.1 + paint_inset[0],
        f.x + space.origin.0 + f.width - paint_inset[1],
        f.y + space.origin.1 + f.height - paint_inset[2],
    ];
    if r0[2] <= r0[0] || r0[3] <= r0[1] {
        return None;
    }
    let src_chain = cb_chain(arena, src, space.root);
    let common = dst_chain
        .iter()
        .zip(&src_chain)
        .take_while(|(a, b)| a == b)
        .count();
    let src_tail = &src_chain[common..];
    let dst_tail = &dst_chain[common..];

    // 1. Walk `src_tail` from the shared ancestor down to `src`.
    let mut src_tf = AxisTransform::IDENTITY;
    let mut src_clips: Vec<(u32, AxisTransform, Rect, bool)> = Vec::new();
    for (idx, &node) in src_tail.iter().enumerate() {
        let is_self = idx + 1 == src_tail.len();
        let s = arena.effective_style(node);
        if has_non_rect_clip(&s) {
            return None;
        }
        src_tf = src_tf.compose(node_axis_transform(arena, node, &s, space)?);
        drop(s);
        if !is_self {
            if let Some((c, both)) = overflow_clip_rect(arena, node, space) {
                src_clips.push((node, src_tf, c, both));
            }
        }
    }
    let mut r_shared = src_tf.map_rect(r0)?;
    for (node, tf, c, both) in src_clips {
        let mapped_c = tf.map_rect(c)?;
        r_shared = intersect(r_shared, mapped_c)?;
        if both {
            let local_r = tf.invert()?.map_rect(r_shared)?;
            if enters_rounded_corner(arena, node, local_r, c) {
                return None;
            }
        }
    }

    // 2. Walk `dst_tail` from the shared ancestor down to the port.
    let mut dst_tf = AxisTransform::IDENTITY;
    let mut dst_clips: Vec<(u32, AxisTransform, Rect, bool)> = Vec::new();
    for (idx, &node) in dst_tail.iter().enumerate() {
        let is_self = idx + 1 == dst_tail.len();
        let s = arena.effective_style(node);
        if has_non_rect_clip(&s) {
            return None;
        }
        dst_tf = dst_tf.compose(node_axis_transform(arena, node, &s, space)?);
        drop(s);
        if !is_self {
            if let Some((c, both)) = overflow_clip_rect(arena, node, space) {
                dst_clips.push((node, dst_tf, c, both));
            }
        }
    }
    let inv_dst_tf = dst_tf.invert()?;
    for (node, tf, c, both) in dst_clips {
        let mapped_c = tf.map_rect(c)?;
        r_shared = intersect(r_shared, mapped_c)?;
        if both {
            let local_r = tf.invert()?.map_rect(r_shared)?;
            if enters_rounded_corner(arena, node, local_r, c) {
                return None;
            }
        }
    }

    // 3. Walk shared containing-block ancestors backward so any shared transform cancels unless
    // an ancestor strictly above it clips overflow.
    let shared = &dst_chain[..common];
    let mut r_cur = r_shared;
    let mut up_tf = AxisTransform::IDENTITY;
    for idx in (0..common).rev() {
        let node = shared[idx];
        let s = arena.effective_style(node);
        if has_non_rect_clip(&s) {
            return None;
        }
        drop(s);
        if node != src {
            if let Some((c, both)) = overflow_clip_rect(arena, node, space) {
                r_cur = intersect(r_cur, c)?;
                if both && enters_rounded_corner(arena, node, r_cur, c) {
                    return None;
                }
            }
        }
        if shared[..idx].iter().any(|&anc| clips_overflow(arena, anc)) {
            let s = arena.effective_style(node);
            let tf = node_axis_transform(arena, node, &s, space)?;
            r_cur = tf.map_rect(r_cur)?;
            up_tf = tf.compose(up_tf);
        }
    }
    let r_final_shared = up_tf.invert()?.map_rect(r_cur)?;
    inv_dst_tf.map_rect(r_final_shared)
}

/// Containing-block ancestor chain from `space.root` (exclusive) down to `slot` (inclusive).
fn cb_chain(arena: &NodeArena, slot: u32, root: Option<u32>) -> Vec<u32> {
    let mut chain = Vec::new();
    let mut cur = slot;
    loop {
        chain.push(cur);
        if root == Some(cur) || arena.is_root(cur) {
            break;
        }
        let pos = crate::style::top_layer::layout_position(arena, cur);
        let next = match pos {
            PositionType::Fixed => {
                let mut anc = arena.parent(cur);
                let mut found = None;
                while let Some(a) = anc {
                    if crate::style::fixed::establishes_cb(arena, a)
                        || root == Some(a)
                        || arena.blocks.holds(a)
                    {
                        found = Some(a);
                        break;
                    }
                    anc = arena.parent(a);
                }
                found
            }
            PositionType::Absolute => {
                let mut anc = arena.parent(cur);
                let mut found = None;
                while let Some(a) = anc {
                    if crate::style::top_layer::layout_position(arena, a) != PositionType::Static
                        || crate::style::fixed::establishes_cb(arena, a)
                        || root == Some(a)
                        || arena.blocks.holds(a)
                        || arena.is_root(a)
                    {
                        found = Some(a);
                        break;
                    }
                    anc = arena.parent(a);
                }
                found
            }
            _ => arena.parent(cur),
        };
        match next {
            Some(a) => cur = a,
            None => break,
        }
    }
    chain.reverse();
    chain
}

fn node_axis_transform(
    arena: &NodeArena,
    slot: u32,
    s: &StyleProps,
    space: &Space,
) -> Option<AxisTransform> {
    let m = &s.mask;
    if s.translate_z != 0.0 || (m.has(StyleId::Perspective) && s.perspective > 0.0) {
        return None;
    }
    if m.has(StyleId::Rotate) && (s.rotate % 360.0).abs() > 1e-4 {
        return None;
    }
    let has_tx = m.has(StyleId::Translate)
        || m.has(StyleId::TranslatePercent)
        || m.has(StyleId::Scale)
        || (m.has(StyleId::Transform) && !s.transform.0.is_empty());
    if !has_tx {
        return Some(AxisTransform::IDENTITY);
    }
    let f = arena.frame(slot);
    let (bx, by, bw, bh) = (
        f.x + space.origin.0,
        f.y + space.origin.1,
        f.width,
        f.height,
    );
    let env = super::owner::env_for(arena, slot, s);
    let ox = bx + s.transform_origin.x.at_basis(&env, bw);
    let oy = by + s.transform_origin.y.at_basis(&env, bh);
    // Start in origin-centered coordinates: translate -> scale -> transform list (CSS Transforms 2).
    let mut mat = [
        1.0f32,
        0.0,
        0.0,
        1.0,
        s.translate.x + s.translate_percent.x * bw / 100.0,
        s.translate.y + s.translate_percent.y * bh / 100.0,
    ];
    if m.has(StyleId::Scale) {
        mat = crate::svg::transform::mul(mat, crate::svg::transform::scale(s.scale.x, s.scale.y));
    }
    if m.has(StyleId::Transform) {
        for tf in &s.transform.0 {
            mat = crate::svg::transform::mul(mat, tf.matrix());
        }
    }
    if mat[1].abs() > 1e-4 || mat[2].abs() > 1e-4 {
        return None;
    }
    let [sx, _, _, sy, tx, ty] = mat;
    if !sx.is_finite() || !sy.is_finite() || !tx.is_finite() || !ty.is_finite() {
        return None;
    }
    // T(ox, oy) * M * T(-ox, -oy)
    Some(AxisTransform {
        sx,
        sy,
        tx: ox + tx - sx * ox,
        ty: oy + ty - sy * oy,
    })
}

/// Scroll containers inside `root` whose content scroll offset translates `slot`.
fn scroll_attachment(arena: &NodeArena, slot: u32, root: Option<u32>) -> ScrollAttachment {
    let mut scrollers = Vec::new();
    let mut fixed_to_viewport = false;
    let mut cur = slot;
    loop {
        if root == Some(cur) || arena.is_root(cur) {
            break;
        }
        let pos = crate::style::top_layer::layout_position(arena, cur);
        match pos {
            PositionType::Fixed => {
                let mut anc = arena.parent(cur);
                let mut found = None;
                while let Some(a) = anc {
                    if crate::style::fixed::establishes_cb(arena, a) {
                        // Fixed to `a`'s padding box: `a`'s own content scroll does not move it,
                        // but scrollers above `a` do.
                        found = Some(a);
                        break;
                    }
                    if root == Some(a) || arena.blocks.holds(a) {
                        found = Some(a);
                        break;
                    }
                    anc = arena.parent(a);
                }
                match found {
                    Some(a) => cur = a,
                    None => {
                        fixed_to_viewport = true;
                        break;
                    }
                }
            }
            PositionType::Absolute => {
                let mut anc = arena.parent(cur);
                let mut via = cur;
                let mut found = None;
                while let Some(a) = anc {
                    if crate::style::top_layer::layout_position(arena, a) != PositionType::Static
                        || crate::style::fixed::establishes_cb(arena, a)
                        || root == Some(a)
                        || arena.blocks.holds(a)
                        || arena.is_root(a)
                    {
                        if area::takes_from(arena, a, via) {
                            scrollers.push(a);
                        }
                        found = Some(a);
                        break;
                    }
                    via = a;
                    anc = arena.parent(a);
                }
                match found {
                    Some(a) => cur = a,
                    None => break,
                }
            }
            _ => {
                let Some(p) = arena.parent(cur) else { break };
                if area::takes_from(arena, p, cur) {
                    scrollers.push(p);
                }
                cur = p;
            }
        }
    }
    scrollers.reverse();
    ScrollAttachment {
        fixed_to_viewport,
        scrollers,
    }
}

/// Whether `a` paints above `b` in LLP 1083.000's paint order, compared where their paths part.
fn paints_above(
    arena: &NodeArena,
    a: u32,
    b: u32,
    rank_cache: &mut HashMap<u32, Vec<i64>>,
) -> bool {
    if a == b {
        return false;
    }
    let pa = ancestors_from_root(arena, a);
    let pb = ancestors_from_root(arena, b);
    let mut i = 0;
    while i < pa.len() && i < pb.len() && pa[i] == pb[i] {
        i += 1;
    }
    // `a` is an ancestor of `b`: a parent's own surface paints behind its descendants.
    if i == pa.len() {
        return false;
    }
    // `b` is an ancestor of `a`: `a` paints above `b`'s content unless its branch under `b` has
    // negative z-index (which paints behind `b`'s in-flow content).
    if i == pb.len() {
        let ca = pa[i];
        let children = arena.children(b);
        let Some(ia) = children.iter().position(|&c| c == ca) else {
            return false;
        };
        let ranks = rank_cache
            .entry(b)
            .or_insert_with(|| crate::paint_order::child_ranks(arena, b));
        return ranks[ia] >= 0;
    }
    // Diverged at top-level roots.
    if i == 0 {
        let roots = arena.roots();
        let ia = roots.iter().position(|&r| r == pa[0]);
        let ib = roots.iter().position(|&r| r == pb[0]);
        return ia > ib;
    }
    let lca = pa[i - 1];
    let (ca, cb) = (pa[i], pb[i]);
    let children = arena.children(lca);
    let (Some(ia), Some(ib)) = (
        children.iter().position(|&c| c == ca),
        children.iter().position(|&c| c == cb),
    ) else {
        return false;
    };
    let ranks = rank_cache
        .entry(lca)
        .or_insert_with(|| crate::paint_order::child_ranks(arena, lca));
    let (ra, rb) = (ranks[ia], ranks[ib]);
    (ra, ia) > (rb, ib)
}

fn ancestors_from_root(arena: &NodeArena, slot: u32) -> Vec<u32> {
    let mut path = Vec::new();
    let mut cur = Some(slot);
    while let Some(s) = cur {
        path.push(s);
        cur = arena.parent(s);
    }
    path.reverse();
    path
}

/// Tri-state own-paint predicate for `slot` and the inset `[top, right, bottom, left]` from its
/// border box to the rectangle it visibly paints (`[0.0; 4]` for a border-box fill).
fn own_paint(arena: &NodeArena, slot: u32) -> (PaintKind, [f32; 4]) {
    if arena.computed_source(slot, StyleId::Visibility).visibility != Visibility::Visible {
        return (PaintKind::Empty, [0.0; 4]);
    }
    let eff = arena.effective_style(slot);
    let s = &*eff;
    if s.opacity <= 0.0 {
        return (PaintKind::Empty, [0.0; 4]);
    }
    if arena.props(slot).str(PropId::BackgroundMaterial).is_some() {
        return (PaintKind::Visible, [0.0; 4]);
    }
    let mut bg_kind = PaintKind::Empty;
    let text_color = arena.computed_source(slot, StyleId::TextColor).text_color;
    if s.background_clip != BackgroundClip::Text {
        let bg = s.background_color.unwrap_or(text_color);
        bg_kind = combine_paint(bg_kind, color_paint(bg));
        if bg_kind != PaintKind::Visible {
            for layer in s.background_image.layers() {
                for stop in &layer.stops {
                    bg_kind = combine_paint(bg_kind, color_paint(stop.color));
                    if bg_kind == PaintKind::Visible {
                        break;
                    }
                }
                if bg_kind == PaintKind::Visible {
                    break;
                }
            }
        }
    }
    let bg_inset = match s.background_clip {
        BackgroundClip::BorderBox => [0.0; 4],
        BackgroundClip::PaddingBox => area::border(arena, slot),
        BackgroundClip::ContentBox => {
            let b = area::border(arena, slot);
            let [pl, pt, pr, pb] = arena.inset(slot).unwrap_or_default().padding;
            [b[0] + pt, b[1] + pr, b[2] + pb, b[3] + pl]
        }
        BackgroundClip::Text => [0.0; 4],
    };
    if bg_kind == PaintKind::Visible && bg_inset == [0.0; 4] {
        return (PaintKind::Visible, [0.0; 4]);
    }
    // Borders paint the whole border box only where their visible widths span across it; a thin
    // border on a transparent wrapper leaves the interior unpainted (D14).
    let f = arena.frame(slot);
    let widths = s.border_widths();
    let colors = s.border_colors(text_color);
    let edge_paint = |e: usize| {
        if widths[e] > 0.0 {
            color_paint(colors[e])
        } else {
            PaintKind::Empty
        }
    };
    let [pt, pr, pb, pl] = [edge_paint(0), edge_paint(1), edge_paint(2), edge_paint(3)];
    let spans_y = f.height > 0.0
        && ((pt != PaintKind::Empty && widths[0] >= f.height - 1e-3)
            || (pb != PaintKind::Empty && widths[2] >= f.height - 1e-3)
            || (pt != PaintKind::Empty
                && pb != PaintKind::Empty
                && widths[0] + widths[2] >= f.height - 1e-3));
    let spans_x = f.width > 0.0
        && ((pl != PaintKind::Empty && widths[3] >= f.width - 1e-3)
            || (pr != PaintKind::Empty && widths[1] >= f.width - 1e-3)
            || (pl != PaintKind::Empty
                && pr != PaintKind::Empty
                && widths[1] + widths[3] >= f.width - 1e-3));
    let mut border_kind = PaintKind::Empty;
    if spans_y {
        let y_kind = match (pt, pb) {
            (PaintKind::Visible, PaintKind::Visible) => PaintKind::Visible,
            (PaintKind::Visible, _) if widths[0] >= f.height - 1e-3 => PaintKind::Visible,
            (_, PaintKind::Visible) if widths[2] >= f.height - 1e-3 => PaintKind::Visible,
            _ => PaintKind::HostDependent,
        };
        border_kind = combine_paint(border_kind, y_kind);
    }
    if spans_x {
        let x_kind = match (pl, pr) {
            (PaintKind::Visible, PaintKind::Visible) => PaintKind::Visible,
            (PaintKind::Visible, _) if widths[3] >= f.width - 1e-3 => PaintKind::Visible,
            (_, PaintKind::Visible) if widths[1] >= f.width - 1e-3 => PaintKind::Visible,
            _ => PaintKind::HostDependent,
        };
        border_kind = combine_paint(border_kind, x_kind);
    }
    if border_kind == PaintKind::Visible {
        return (PaintKind::Visible, [0.0; 4]);
    }
    let replaced = match arena.node_type(slot) {
        NodeType::Image | NodeType::Canvas | NodeType::Video | NodeType::WebView => {
            PaintKind::Visible
        }
        NodeType::Control | NodeType::NativeView | NodeType::TextInput | NodeType::Svg => {
            PaintKind::HostDependent
        }
        _ => PaintKind::Empty,
    };
    if replaced == PaintKind::Visible {
        return (PaintKind::Visible, [0.0; 4]);
    }
    if bg_kind == PaintKind::Visible {
        return (PaintKind::Visible, bg_inset);
    }
    let whole = combine_paint(border_kind, replaced);
    if whole != PaintKind::Empty {
        return (whole, [0.0; 4]);
    }
    (bg_kind, bg_inset)
}

fn combine_paint(a: PaintKind, b: PaintKind) -> PaintKind {
    match (a, b) {
        (PaintKind::Visible, _) | (_, PaintKind::Visible) => PaintKind::Visible,
        (PaintKind::HostDependent, _) | (_, PaintKind::HostDependent) => PaintKind::HostDependent,
        (PaintKind::Empty, PaintKind::Empty) => PaintKind::Empty,
    }
}

fn color_paint(c: ColorValue) -> PaintKind {
    match c {
        ColorValue::Fixed(col) => {
            if col.a() > 0 {
                PaintKind::Visible
            } else {
                PaintKind::Empty
            }
        }
        ColorValue::LightDark(a, b) => match (a.a() > 0, b.a() > 0) {
            (true, true) => PaintKind::Visible,
            (false, false) => PaintKind::Empty,
            _ => PaintKind::HostDependent,
        },
        ColorValue::Wide(id) => match crate::style::wide::wide(id) {
            Some(w) => match (w.half(false).alpha > 0.0, w.half(true).alpha > 0.0) {
                (true, true) => PaintKind::Visible,
                (false, false) => PaintKind::Empty,
                _ => PaintKind::HostDependent,
            },
            None => PaintKind::HostDependent,
        },
        // Semantic/platform/profiled roles resolve on the host; standard roles are visible,
        // except transparent ones. Keep conservative host-dependent only for profiled colors.
        ColorValue::Role(_) | ColorValue::Platform(_) => PaintKind::Visible,
        ColorValue::Profiled(_) => PaintKind::HostDependent,
        ColorValue::Moving(_, a) => {
            if a > 0 {
                PaintKind::Visible
            } else {
                PaintKind::Empty
            }
        }
    }
}

/// Tallest strip of positive height ending at `edge_y` whose every horizontal slice is covered
/// across `[port_left + tol, port_right - tol]` by the union of `surfaces`.
fn strip_for_edge(
    surfaces: &[&SurfaceRect],
    port_left: f32,
    port_right: f32,
    port_top: f32,
    edge_y: f32,
    tol: f32,
) -> Option<Strip> {
    let want_left = port_left + tol;
    let want_right = port_right - tol;
    if want_right <= want_left || edge_y <= port_top {
        return None;
    }
    let mut ys = Vec::with_capacity(surfaces.len() * 2 + 1);
    ys.push(edge_y);
    for s in surfaces {
        if s.rect[3] <= port_top || s.rect[1] >= edge_y {
            continue;
        }
        if s.rect[2] <= port_left || s.rect[0] >= port_right {
            continue;
        }
        ys.push(s.rect[1].clamp(port_top, edge_y));
        ys.push(s.rect[3].clamp(port_top, edge_y));
    }
    ys.sort_by(|a, b| a.total_cmp(b));
    ys.dedup_by(|a, b| (*a - *b).abs() <= 1e-4);

    let mut strip_top = edge_y;
    let mut attachments: Vec<ScrollAttachment> = Vec::new();
    let mut intervals: Vec<(f32, f32)> = Vec::new();
    for pair in ys.windows(2).rev() {
        let (y_lo, y_hi) = (pair[0], pair[1]);
        if y_hi - y_lo <= 1e-4 {
            continue;
        }
        let y_mid = 0.5 * (y_lo + y_hi);
        intervals.clear();
        for s in surfaces {
            if s.rect[1] <= y_mid
                && s.rect[3] >= y_mid
                && s.rect[2] > port_left
                && s.rect[0] < port_right
            {
                intervals.push((s.rect[0], s.rect[2]));
            }
        }
        if !covers_span(&mut intervals, want_left, want_right) {
            break;
        }
        strip_top = y_lo;
        for s in surfaces {
            if s.rect[1] <= y_mid
                && s.rect[3] >= y_mid
                && s.rect[2] > port_left
                && s.rect[0] < port_right
                && !attachments.contains(&s.attachment)
            {
                attachments.push(s.attachment.clone());
            }
        }
    }
    (strip_top < edge_y - 1e-4).then_some(Strip {
        top: strip_top,
        bottom: edge_y,
        attachments,
    })
}

fn covers_span(intervals: &mut [(f32, f32)], left: f32, right: f32) -> bool {
    if intervals.is_empty() {
        return false;
    }
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut covered_to = left;
    for &(x0, x1) in intervals.iter() {
        if x1 <= covered_to {
            continue;
        }
        if x0 > covered_to + 1e-3 {
            return false;
        }
        covered_to = covered_to.max(x1);
        if covered_to >= right - 1e-3 {
            return true;
        }
    }
    covered_to >= right - 1e-3
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = a[2].min(b[2]);
    let y1 = a[3].min(b[3]);
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1, y1])
}
