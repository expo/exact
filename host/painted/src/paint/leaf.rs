//! Fast paint path for plain leaf `view` boxes with no children, props,
//! effects, layers, or non-translate motion.
use super::*;

#[cfg(test)]
std::thread_local! {
    /// Test-only switch to force the general walk for leaf parity comparisons.
    pub(crate) static DISABLE_FAST_PATH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Painter {
    /// Paint a plain leaf `view` directly, bypassing `BoxPaint` capture,
    /// `BoxGeometry`, layer/spatial checks, and child/overlay walks. Returns
    /// `false` if any feature requires the general walk.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_leaf_view(
        &mut self,
        walk: &mut Walk<'_, '_>,
        node: &NodeRef<'_>,
        p: &Presented,
        visible: bool,
        pointer_events: exact_kernel::PointerEvents,
        ts: Transform,
        offset: PaintOffset,
        clip_rect: Option<Rect4>,
    ) -> bool {
        #[cfg(test)]
        if DISABLE_FAST_PATH.with(std::cell::Cell::get) {
            return false;
        }
        if node.node_type != NodeType::View
            || node.child_nodes().len() != 0
            || !node.props.is_empty()
            || walk.in_recolored_layer
            || walk.hit_space.is_some()
            || walk.scrollbar_cover
            || walk.scene.focus == Some(node.id)
            || self.rows.recording.is_some()
            || self.split.is_some()
            || !self.overlays.is_empty()
            || !self.placements.is_empty()
            || self.stage.has_replays()
            || self.flatten == Some(node.id)
            || self.feedback.0 == Some(node.id)
            || self.feedback.1 == Some(node.id)
            || self.held_press == Some(node.id)
            || crate::hatches::reader::hosted(node.id).is_some()
            || self.ripples.on(node).is_some()
        {
            return false;
        }
        // `neutral::row` draws a separator when the parent is a list.
        if node
            .parent
            .and_then(|pid| walk.scene.kernel.node(pid))
            .is_some_and(|parent| {
                parent.node_type == NodeType::List || parent.props.get(PropId::ListStyle).is_some()
            })
        {
            return false;
        }
        if p.opacity != 1.0
            || p.scale != (1.0, 1.0)
            || p.rotate != 0.0
            || p.rotate_axis.is_3d()
            || p.press != 1.0
            || p.press_translate != [0.0; 4]
            || p.press_background != 0.0
            || p.press_color != 0.0
            || p.layout != [0.0; 4]
            || p.lowered != 0
            || p.dark.is_some()
            || !p.colors.is_empty()
            || p.looks != [false, false]
            || p.reach != [0.0; 4]
            || p.extension != [0.0; 4]
            || p.scroll.is_some()
        {
            return false;
        }
        let s = node.style;
        // Require an authored background color so sheet contrast palettes and
        // `stage.bare` never take the fast path.
        if !s.written.has(StyleId::BackgroundColor)
            || s.translate_z != 0.0
            || !s.box_shadow.0.is_empty()
            || !s.backdrop_filter.is_none()
            || !s.filter.is_none()
            || s.mask.has(StyleId::ClipPath)
            || s.mask.has(StyleId::MaskImage)
            || s.mask.has(StyleId::BackgroundImage)
            || s.mask.has(StyleId::OutlineWidth)
            || s.mask.has(StyleId::OutlineStyle)
            || !s.transform.0.is_empty()
            || s.perspective > 0.0
            || s.mask.has(StyleId::CornerShape)
            || s.overflow_x != Overflow::Visible
            || s.overflow_y != Overflow::Visible
            || matches!(
                s.position_type,
                exact_kernel::PositionType::Fixed | exact_kernel::PositionType::Sticky
            )
            || s.mask.has(StyleId::ViewTransitionNew)
            || !matches!(
                s.background_clip,
                exact_kernel::BackgroundClip::BorderBox | exact_kernel::BackgroundClip::PaddingBox
            )
        {
            return false;
        }
        let Some(bg_val) = s.background_color else {
            return false;
        };
        let bg = rgba(bg_val.resolve(self.dark));
        let widths = s.border_widths();
        let has_border = widths != [0.0; 4];
        let border_colors = if has_border {
            if bg[3] != 255
                || !widths.iter().all(|&w| w > 0.0)
                || [
                    s.border_style_top,
                    s.border_style_right,
                    s.border_style_bottom,
                    s.border_style_left,
                ] != [exact_kernel::BorderStyle::Solid; 4]
            {
                return false;
            }
            let Some(c0) = s.border_color_top else {
                return false;
            };
            if s.border_color_right != Some(c0)
                || s.border_color_bottom != Some(c0)
                || s.border_color_left != Some(c0)
            {
                return false;
            }
            let bc = rgba(c0.resolve(self.dark));
            if bc[3] != 255 {
                return false;
            }
            Some([bc; 4])
        } else {
            if s.background_clip != exact_kernel::BackgroundClip::BorderBox {
                return false;
            }
            None
        };

        let raw_dims = [
            &s.border_radius_top_left,
            &s.border_radius_top_right,
            &s.border_radius_bottom_right,
            &s.border_radius_bottom_left,
        ];
        if !raw_dims.iter().all(|d| {
            matches!(
                d,
                Dimension::Points(_)
                    | Dimension::Percent(_)
                    | Dimension::Auto
                    | Dimension::Calc(..)
            )
        }) {
            return false;
        }

        let rect = self.node_rect(node, offset, p);
        let (x, y, w, h) = rect;
        let box_ts = if p.moves() {
            let origin = s.transform_origin.resolve(w, h);
            ts.pre_concat(p.transform(rect, origin))
        } else {
            ts
        };
        // Viewport edge bleed (`bleed.rs`) only applies when bands are non-zero
        // and the unrotated box touches or passes a viewport edge.
        if self.bands != [0.0; 4]
            && box_ts.sx == 1.0
            && box_ts.sy == 1.0
            && box_ts.kx == 0.0
            && box_ts.ky == 0.0
        {
            let (vw, vh) = self.viewport;
            let (bx, by) = (x + box_ts.tx, y + box_ts.ty);
            if -by > -0.5 || bx + w - vw > -0.5 || by + h - vh > -0.5 || -bx > -0.5 {
                return false;
            }
        }

        let radii = border::reduced(
            border::resolve_radii(raw_dims.map(Dimension::clone), &border::NO_ENV, w, h),
            w,
            h,
        );
        let outer = Shape {
            rect,
            radii,
            corners: None,
        };
        let ring = if let Some(colors) = border_colors {
            let styles = [
                s.border_style_top,
                s.border_style_right,
                s.border_style_bottom,
                s.border_style_left,
            ];
            let Some(ring) = border::simple_ring(&outer, widths, colors, styles) else {
                return false;
            };
            Some(ring)
        } else {
            None
        };

        // Sample dynamic filter/clip callbacks last, caching any result on
        // `walk` so the general walk never invokes the closures twice on fallback.
        let sampled_filter = (walk.scene.filters)(node.id);
        if sampled_filter.is_some() {
            walk.sampled_filter = Some((node.id, sampled_filter));
            return false;
        }
        let sampled_clip = (walk.scene.clips)(node.id);
        if sampled_clip.is_some() {
            walk.sampled_filter = Some((node.id, None));
            walk.sampled_clip = Some((node.id, sampled_clip));
            return false;
        }

        if p.moves() {
            self.damage.unsupported = true;
        }
        walk.boxes.push(PaintedBox {
            baseline: None,
            text_origin: None,
            rounded_border: None,
            shape_clips: Vec::new(),
            id: node.id,
            pointer_hit: pointer_events != exact_kernel::PointerEvents::None && visible,
            visible,
            projective: None,
            affine: Some((box_ts, rect)),
            hit: None,
            unpress: Transform::identity(),
            rect: bbox(box_ts, rect),
            clip: clip_rect,
            scroll: None,
        });
        if !visible || w <= 0.0 || h <= 0.0 {
            return true;
        }
        if let Some((border_color, ((outer_rect, outer_radii), (inner_rect, inner_radii)))) = ring {
            self.backend.fill(
                &Shape {
                    rect: outer_rect,
                    radii: outer_radii,
                    corners: None,
                },
                border_color,
                box_ts,
            );
            if inner_rect.2 > 0.0 && inner_rect.3 > 0.0 {
                self.backend.fill(
                    &Shape {
                        rect: inner_rect,
                        radii: inner_radii,
                        corners: None,
                    },
                    bg,
                    box_ts,
                );
            }
        } else if bg[3] > 0 {
            self.backend.fill(&outer, bg, box_ts);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::DISABLE_FAST_PATH;
    use crate::paint::{PaintedBox, Painter, Presented, Scene};
    use crate::presenter::{PainterChoice, Presenter};
    use exact_kernel::ViewId;
    use std::collections::BTreeMap;

    fn box_summary(
        boxes: &[PaintedBox],
    ) -> Vec<(
        ViewId,
        bool,
        bool,
        (f32, f32, f32, f32),
        Option<(tiny_skia::Transform, (f32, f32, f32, f32))>,
    )> {
        boxes
            .iter()
            .map(|b| (b.id, b.visible, b.pointer_hit, b.rect, b.affine))
            .collect()
    }

    #[test]
    fn leaf_fast_path_matches_general_walk_on_raster_and_recorder() {
        let source = r##"
component App
  view
    view width=200 height=200 position="relative"
      view position="absolute" left=10 top=10 width=40.5 height=40.5 background-color="#336699" border-radius="50%" border-width=2 border-style="solid" border-color="#ffffff"
      view position="absolute" left=70 top=10 width=30 height=30 background-color="#ee4444" translate="0px 0px 12px"
      view position="absolute" left=0 top=0 width=20 height=20 background-color="#445566"
      list position="absolute" left=10 top=70 width=100 height=60
        view width=100 height=24 background-color="#22aa22"
"##;
        let (p, error) = Presenter::boot_with(
            &crate::test_plan(source),
            (),
            (200., 200.),
            2.,
            std::path::PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        let k = p.host().kernel();
        let root_view = k.roots()[0];
        let leaf = k.node(root_view).unwrap().child_nodes().nth(0).unwrap().id;
        let filtered_leaf = k.node(root_view).unwrap().child_nodes().nth(2).unwrap().id;

        for pixel_grid in [false, true] {
            for translate in [(0.0f32, 0.0f32), (17.25, -4.5)] {
                let presented = |id: ViewId| {
                    if id == leaf {
                        Presented {
                            translate,
                            ..Presented::IDENTITY
                        }
                    } else {
                        Presented::IDENTITY
                    }
                };
                let filters = |id: ViewId| {
                    (id == filtered_leaf).then(|| {
                        exact_motion::FilterValue(vec![exact_motion::FilterStep {
                            kind: exact_motion::FilterKind::Brightness,
                            args: [0.5, 0.0, 0.0],
                            light: exact_motion::Value::scalar(0.0),
                            dark: exact_motion::Value::scalar(0.0),
                            current: 0.0,
                        }])
                    })
                };
                let roots = k.roots();
                let scaled = Default::default();
                let scroll = BTreeMap::new();
                let images = BTreeMap::new();
                let controls = BTreeMap::new();
                let chosen = BTreeMap::new();
                let scene = Scene {
                    kernel: k,
                    roots: &roots,
                    hidden: &|_| false,
                    presented: &presented,
                    scaled_presented: &scaled,
                    paths: &|_| None,
                    filters: &filters,
                    clips: &|_| None,
                    scroll: &scroll,
                    page: (0., 0.),
                    images: &images,
                    focus: None,
                    selection: None,
                    caret_upstream: false,
                    pointer: None,
                    controls: &controls,
                    chosen: &chosen,
                    menu: None,
                };

                // Raster parity (CPU pixels + boxes) with viewport bands active.
                let paint_raster = |disable: bool| {
                    DISABLE_FAST_PATH.with(|c| c.set(disable));
                    let mut painter = Painter::new(
                        p.text().clone(),
                        2.0,
                        Box::new(crate::raster::Raster::new()),
                    );
                    painter.bands = [8.0, 0.0, 0.0, 8.0];
                    if pixel_grid {
                        painter.enable_test_pixel_grid();
                    }
                    let frame = painter.paint(&scene, (200.0, 200.0)).unwrap();
                    DISABLE_FAST_PATH.with(|c| c.set(false));
                    (frame.pixmap.data().to_vec(), box_summary(&frame.boxes))
                };
                let (fast_pix, fast_boxes) = paint_raster(false);
                let (gen_pix, gen_boxes) = paint_raster(true);
                assert_eq!(fast_boxes, gen_boxes, "boxes differ (grid={pixel_grid})");
                assert_eq!(fast_pix, gen_pix, "pixels differ (grid={pixel_grid})");

                // Recorder parity (Android op stream + boxes).
                let paint_recorder = |disable: bool| {
                    DISABLE_FAST_PATH.with(|c| c.set(disable));
                    crate::canvas::FINISHED.with(|f| *f.borrow_mut() = None);
                    let mut painter = Painter::new(
                        p.text().clone(),
                        2.0,
                        Box::new(crate::canvas::Recorder::new()),
                    );
                    painter.bands = [8.0, 0.0, 0.0, 8.0];
                    if pixel_grid {
                        painter.enable_test_pixel_grid();
                    }
                    let frame = painter.paint(&scene, (200.0, 200.0)).unwrap();
                    let ops = crate::canvas::FINISHED
                        .with(|f| f.borrow_mut().take())
                        .unwrap_or_default();
                    DISABLE_FAST_PATH.with(|c| c.set(false));
                    (ops, box_summary(&frame.boxes))
                };
                let (fast_ops, fast_rec_boxes) = paint_recorder(false);
                let (gen_ops, gen_rec_boxes) = paint_recorder(true);
                assert_eq!(fast_rec_boxes, gen_rec_boxes);
                assert_eq!(fast_ops, gen_ops, "canvas ops differ (grid={pixel_grid})");
            }
        }
    }

    #[test]
    fn lowered_recolored_bordered_box_keeps_background_as_first_rrect() {
        let source = r##"
component App
  view
    view testId="box" width=80 height=40 background-color="#336699" border-radius=8 border-width=2 border-style="solid" border-color="#ffffff"
"##;
        let (p, error) = Presenter::boot_with(
            &crate::test_plan(source),
            (),
            (100., 100.),
            1.,
            std::path::PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        let k = p.host().kernel();
        let box_id = k.node_by_key(k.find_by_test_id("box")[0]).unwrap().id;
        let presented = |id: ViewId| {
            if id == box_id {
                Presented {
                    lowered: crate::host::lower::LOWER_COLOR,
                    ..Presented::IDENTITY
                }
            } else {
                Presented::IDENTITY
            }
        };
        let roots = k.roots();
        let scaled = Default::default();
        let scroll = BTreeMap::new();
        let images = BTreeMap::new();
        let controls = BTreeMap::new();
        let chosen = BTreeMap::new();
        let scene = Scene {
            kernel: k,
            roots: &roots,
            hidden: &|_| false,
            presented: &presented,
            scaled_presented: &scaled,
            paths: &|_| None,
            filters: &|_| None,
            clips: &|_| None,
            scroll: &scroll,
            page: (0., 0.),
            images: &images,
            focus: None,
            selection: None,
            caret_upstream: false,
            pointer: None,
            controls: &controls,
            chosen: &chosen,
            menu: None,
        };
        crate::canvas::FINISHED.with(|f| *f.borrow_mut() = None);
        let mut painter = Painter::new(
            p.text().clone(),
            1.0,
            Box::new(crate::canvas::Recorder::new()),
        );
        painter.paint(&scene, (100.0, 100.0)).unwrap();
        let ops = crate::canvas::FINISHED
            .with(|f| f.borrow_mut().take())
            .expect("canvas ops");
        // Find the lowered box's LAYER_SET (op 30) body and verify its first RRECT
        // carries the background color (#336699 -> ARGB 0xff336699), not the border.
        let mut i = 0;
        let mut first_rrect_color = None;
        while i < ops.len() {
            let next = crate::canvas::stream::end(&ops, i).expect("valid op");
            if ops[i] == 30 {
                let body = &ops[i + 3 + 17..next];
                let mut j = 0;
                while j < body.len() {
                    if body[j] == crate::canvas::RRECT {
                        first_rrect_color = Some(body[j + 1]);
                        break;
                    }
                    j = crate::canvas::stream::end(body, j).expect("valid body op");
                }
                break;
            }
            i = next;
        }
        assert_eq!(
            first_rrect_color,
            Some(0xff33_6699),
            "Layers.kt recolors the first RRECT in LAYER_SET as the box background"
        );
    }

    #[test]
    fn leaf_bails_on_inset_border_partial_sides_parent_lower_color_and_samples_callbacks_once() {
        use std::cell::Cell;

        let source = r##"
component App
  view
    view width=160 height=160 position="relative"
      view testId="inset_box" position="absolute" left=8 top=8 width=40 height=40 background-color="#336699" border-width=3 border-style="inset" border-color="#ffffff"
      view testId="one_side" position="absolute" left=60 top=8 width=40 height=40 background-color="#336699" border-left-width=4 border-style="solid" border-color="#ffffff" border-radius=6
      view testId="recolor_parent" position="absolute" left=8 top=60 width=60 height=60
        view testId="recolor_child" width=40 height=40 background-color="#336699" border-width=2 border-style="solid" border-color="#ffffff" border-radius=8
"##;
        let (p, error) = Presenter::boot_with(
            &crate::test_plan(source),
            (),
            (160., 160.),
            2.,
            std::path::PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        let k = p.host().kernel();
        let parent_id = k
            .node_by_key(k.find_by_test_id("recolor_parent")[0])
            .unwrap()
            .id;
        let child_id = k
            .node_by_key(k.find_by_test_id("recolor_child")[0])
            .unwrap()
            .id;
        let roots = k.roots();
        let scaled = Default::default();
        let scroll = BTreeMap::new();
        let images = BTreeMap::new();
        let controls = BTreeMap::new();
        let chosen = BTreeMap::new();

        // 1. Pixel parity between leaf fast path and general walk on inset + 1-sided borders.
        let render = |disable_fast: bool| {
            let filter_calls = Cell::new(0usize);
            let clip_calls = Cell::new(0usize);
            let filters = |id: ViewId| {
                if id == child_id {
                    filter_calls.set(filter_calls.get() + 1);
                }
                None
            };
            let clips = |id: ViewId| {
                if id == child_id {
                    clip_calls.set(clip_calls.get() + 1);
                }
                None
            };
            let presented = |id: ViewId| {
                if id == parent_id {
                    Presented {
                        lowered: crate::host::lower::LOWER_COLOR,
                        ..Presented::IDENTITY
                    }
                } else {
                    Presented::IDENTITY
                }
            };
            let scene = Scene {
                kernel: k,
                roots: &roots,
                hidden: &|_| false,
                presented: &presented,
                scaled_presented: &scaled,
                paths: &|_| None,
                filters: &filters,
                clips: &clips,
                scroll: &scroll,
                page: (0., 0.),
                images: &images,
                focus: None,
                selection: None,
                caret_upstream: false,
                pointer: None,
                controls: &controls,
                chosen: &chosen,
                menu: None,
            };
            let mut painter = Painter::new(
                p.text().clone(),
                2.0,
                Box::new(crate::raster::Raster::transparent()),
            );
            DISABLE_FAST_PATH.with(|c| c.set(disable_fast));
            let frame = painter.paint(&scene, (160.0, 160.0)).unwrap();
            DISABLE_FAST_PATH.with(|c| c.set(false));
            assert!(
                filter_calls.get() <= 1 && clip_calls.get() <= 1,
                "callbacks must be sampled at most once per node (filters={}, clips={})",
                filter_calls.get(),
                clip_calls.get()
            );
            frame.pixmap.data().to_vec()
        };
        assert_eq!(render(false), render(true));

        // 2. Inside a parent LOWER_COLOR layer, child with opaque border keeps
        // background-first RRECT order instead of border-first `paint_opaque_ring`.
        let presented = |id: ViewId| {
            if id == parent_id {
                Presented {
                    lowered: crate::host::lower::LOWER_COLOR,
                    ..Presented::IDENTITY
                }
            } else {
                Presented::IDENTITY
            }
        };
        let scene = Scene {
            kernel: k,
            roots: &roots,
            hidden: &|_| false,
            presented: &presented,
            scaled_presented: &scaled,
            paths: &|_| None,
            filters: &|_| None,
            clips: &|_| None,
            scroll: &scroll,
            page: (0., 0.),
            images: &images,
            focus: None,
            selection: None,
            caret_upstream: false,
            pointer: None,
            controls: &controls,
            chosen: &chosen,
            menu: None,
        };
        crate::canvas::FINISHED.with(|f| *f.borrow_mut() = None);
        let mut painter = Painter::new(
            p.text().clone(),
            1.0,
            Box::new(crate::canvas::Recorder::new()),
        );
        painter.paint(&scene, (160.0, 160.0)).unwrap();
        let ops = crate::canvas::FINISHED
            .with(|f| f.borrow_mut().take())
            .expect("canvas ops");
        let mut i = 0;
        let mut first_rrect_color = None;
        while i < ops.len() {
            let next = crate::canvas::stream::end(&ops, i).expect("valid op");
            if ops[i] == 30 {
                let body = &ops[i + 3 + 17..next];
                let mut j = 0;
                while j < body.len() {
                    if body[j] == crate::canvas::RRECT {
                        first_rrect_color = Some(body[j + 1]);
                        break;
                    }
                    j = crate::canvas::stream::end(body, j).expect("valid body op");
                }
                break;
            }
            i = next;
        }
        assert_eq!(
            first_rrect_color,
            Some(0xff33_6699),
            "child inside parent LOWER_COLOR layer must not emit border-first RRECT"
        );
    }
}
