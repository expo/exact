//! Runtime Forma theme mode (`setMode(axis, value)`) colour remapping for native hosts.
//! Maps baked default-slice `[light, dark]` colour pairs from `plan.theme` to the active
//! slice in `plan.theme_slices` before publishing scene side tables.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use exact_plan::Plan;

#[derive(Default)]
pub(crate) struct ThemeModeRemap {
    axes: Vec<usize>,
    tuple: usize,
    pairs: BTreeMap<[u32; 2], [u32; 2]>,
    pub(crate) dirty: bool,
}

impl ThemeModeRemap {
    pub(crate) fn new(plan: &Plan) -> Self {
        Self {
            axes: alloc::vec![0; plan.axes.len()],
            tuple: 0,
            pairs: BTreeMap::new(),
            dirty: false,
        }
    }

    pub(crate) fn set_mode(&mut self, plan: &Plan, axis_name: &str, value_name: &str) -> bool {
        let Some((axis_idx, axis)) = plan
            .axes
            .iter()
            .enumerate()
            .find(|(_, a)| plan.str(a.name) == axis_name)
        else {
            return false;
        };
        let raw = plan.str(axis.values);
        let Some(val_idx) = raw.split('|').position(|v| v == value_name) else {
            return false;
        };
        if self.axes.len() != plan.axes.len() {
            self.axes.resize(plan.axes.len(), 0);
        }
        if self.axes[axis_idx] == val_idx {
            return false;
        }
        self.axes[axis_idx] = val_idx;
        let mut tuple = 0usize;
        for (i, a) in plan.axes.iter().enumerate() {
            let count = plan.str(a.values).bytes().filter(|&b| b == b'|').count() + 1;
            tuple = tuple * count + self.axes[i];
        }
        self.tuple = tuple;
        self.rebuild(plan);
        self.dirty = true;
        true
    }

    fn rebuild(&mut self, plan: &Plan) {
        self.pairs.clear();
        if self.tuple == 0 {
            return;
        }
        for row in &plan.theme {
            if row.kind != 0 || row.slices.len == 0 {
                continue;
            }
            let slice_idx = self.tuple.min((row.slices.len as usize).saturating_sub(1));
            let Some(slice) = plan.theme_slices.get(row.slices.start as usize + slice_idx) else {
                continue;
            };
            let Some(from) = parse_pair(plan.str(row.value)) else {
                continue;
            };
            let Some(to) = parse_pair(plan.str(slice.value)) else {
                continue;
            };
            if from != to {
                self.pairs.insert(from, to);
            }
        }
    }

    #[inline]
    pub(crate) fn active(&self) -> bool {
        !self.pairs.is_empty()
    }

    #[inline]
    fn map_pair(&self, light: &mut u32, dark: &mut u32) {
        if let Some(&[nl, nd]) = self.pairs.get(&[*light, *dark]) {
            *light = nl;
            *dark = nd;
        }
    }

    pub(crate) fn remap_node(&self, node: u32, sides: &mut exact_scene::Sides) {
        if !self.active() {
            return;
        }
        let key = u64::from(node);
        if let Some((p, _)) = sides.paints.get_mut(&key) {
            self.map_pair(&mut p.background_light, &mut p.background_dark);
            self.map_pair(&mut p.top_light, &mut p.top_dark);
            self.map_pair(&mut p.right_light, &mut p.right_dark);
            self.map_pair(&mut p.bottom_light, &mut p.bottom_dark);
            self.map_pair(&mut p.left_light, &mut p.left_dark);
        }
        if let Some((c, _)) = sides.colours.get_mut(&key) {
            self.map_pair(&mut c.light, &mut c.dark);
        }
        #[cfg(exact_native)]
        if let Some((m, _)) = sides.materials.get_mut(&key) {
            self.map_pair(&mut m.tint_light, &mut m.tint_dark);
        }
        #[cfg(exact_native)]
        if let Some((g, _)) = sides.gradients.get_mut(&key) {
            let count = (g.light.count.min(g.dark.count) as usize).min(g.light.stops.len());
            for i in 0..count {
                self.map_pair(&mut g.light.stops[i].rgba, &mut g.dark.stops[i].rgba);
            }
        }
        #[cfg(exact_vectors)]
        if let Some((v, _)) = sides.vectors.get_mut(&key) {
            self.map_pair(&mut v.light, &mut v.dark);
            self.map_pair(&mut v.fill_light, &mut v.fill_dark);
            self.map_pair(&mut v.stroke_light, &mut v.stroke_dark);
        }
        #[cfg(all(exact_native, exact_scene_admission))]
        if let Some((s, _)) = sides.scopes.get_mut(&key) {
            self.map_pair(&mut s.light, &mut s.dark);
            self.map_pair(&mut s.caret_light, &mut s.caret_dark);
        }
        #[cfg(exact_native)]
        if let Some((b, _)) = sides.button_faces.get_mut(&key) {
            self.map_pair(&mut b.tint_light, &mut b.tint_dark);
        }
        #[cfg(exact_native)]
        if let Some((pf, _)) = sides.press_feedback.get_mut(&key) {
            self.map_pair(&mut pf.bg_light, &mut pf.bg_dark);
        }
        #[cfg(exact_native)]
        if let Some((f, _)) = sides.fields.get_mut(&key) {
            self.map_pair(&mut f.light, &mut f.dark);
        }
        #[cfg(exact_native)]
        if let Some((_, wire)) = sides.shadows.get_mut(&key) {
            if let Ok(mut layers) = exact_scene::shadow::decode_base64_wire(wire) {
                let mut changed = false;
                for layer in &mut layers {
                    let (ol, od) = (layer.light_rgba, layer.dark_rgba);
                    self.map_pair(&mut layer.light_rgba, &mut layer.dark_rgba);
                    if layer.light_rgba != ol || layer.dark_rgba != od {
                        changed = true;
                    }
                }
                if changed {
                    if let Ok(encoded) = exact_scene::shadow::encode_base64_wire(&layers) {
                        *wire = encoded;
                    }
                }
            }
        }
        #[cfg(exact_canvas_images)]
        if let Some((im, _)) = sides.imagery.get_mut(&key) {
            self.map_pair(&mut im.light, &mut im.dark);
            self.map_pair(&mut im.palette_1_light, &mut im.palette_1_dark);
            self.map_pair(&mut im.palette_2_light, &mut im.palette_2_dark);
            self.map_pair(&mut im.palette_3_light, &mut im.palette_3_dark);
        }
    }
}

fn parse_pair(text: &str) -> Option<[u32; 2]> {
    let s = text.trim();
    if let Some(c) = parse_hex(s) {
        return Some([c, c]);
    }
    let inner = s.strip_prefix("light-dark(")?.strip_suffix(')')?;
    let (l, d) = inner.split_once(',')?;
    Some([parse_hex(l.trim())?, parse_hex(d.trim())?])
}

fn parse_hex(s: &str) -> Option<u32> {
    let hex = s.strip_prefix('#')?;
    match hex.len() {
        6 => u32::from_str_radix(hex, 16).ok().map(|rgb| (rgb << 8) | 0xff),
        8 => u32::from_str_radix(hex, 16).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_light_dark_and_hex_pairs() {
        assert_eq!(
            parse_pair("light-dark(#6246a0, #c3aeff)"),
            Some([0x6246_a0ff, 0xc3ae_ffff])
        );
        assert_eq!(parse_pair("#11223344"), Some([0x1122_3344, 0x1122_3344]));
        assert_eq!(parse_pair("transparent"), None);
    }

    #[test]
    fn remaps_paint_and_text_colour_for_active_slice() {
        let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
        b.axis("hue", &["h295", "h25"]);
        b.axis("boost", &["off", "on"]);
        b.theme_token(
            "primary.main",
            "",
            "light-dark(#6246a0, #c3aeff)",
            0,
            &[
                "light-dark(#6246a0, #c3aeff)",
                "light-dark(#553890, #d4c0ff)",
                "light-dark(#a04646, #ffaeae)",
                "light-dark(#903838, #ffc0c0)",
            ],
        );
        let plan = b.finish().unwrap();
        let mut remap = ThemeModeRemap::new(&plan);
        assert!(!remap.active());
        assert!(remap.set_mode(&plan, "hue", "h25"));
        assert!(remap.dirty);
        assert!(remap.active());

        let mut sides = exact_scene::Sides::default();
        sides.colours.insert(
            7,
            (exact_scene::TextColour::new(7, 0x6246_a0ff, 0xc3ae_ffff), alloc::string::String::new()),
        );
        sides.paints.insert(
            7,
            (
                exact_scene::Paint {
                    node: 7,
                    background_light: 0x6246_a0ff,
                    background_dark: 0xc3ae_ffff,
                    ..Default::default()
                },
                alloc::string::String::new(),
            ),
        );
        remap.remap_node(7, &mut sides);
        assert_eq!(sides.colours[&7].0.light, 0xa046_46ff);
        assert_eq!(sides.colours[&7].0.dark, 0xffae_aeff);
        assert_eq!(sides.paints[&7].0.background_light, 0xa046_46ff);
        assert_eq!(sides.paints[&7].0.background_dark, 0xffae_aeff);

        assert!(remap.set_mode(&plan, "boost", "on"));
        assert_eq!(remap.tuple, 3);
        assert!(remap.set_mode(&plan, "hue", "h295"));
        assert!(remap.set_mode(&plan, "boost", "off"));
        assert!(!remap.active());
    }
}
