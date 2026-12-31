//! The solvers' style of a box, shared with the boxes of its kind that are styled alike.
use super::*;

// A repeated row can evict its first style before the next row starts.
// Keep a small group of styles between turns.
pub(super) const KEPT_STYLES: usize = 8;
const TURN_STYLES: usize = 48;

pub(super) fn style_candidate(old: &ComputedStyle, new: &ComputedStyle) -> bool {
    old.width == new.width && (new.position != 2 || old.insets[0] == new.insets[0])
}

impl CoreLayoutDriver {
    pub(super) fn solve_uncached(
        &mut self,
        id: SlotId,
        kind: LayoutKind,
        style: &ComputedStyle,
        space: Constraints,
    ) -> Result<Option<BoxStyle>, CoreFault> {
        self.math_slot = Some((id, style.direction == exact_core::style_ir::Direction::Rtl));
        let is_math = self.track_math(id, style);
        if !self.covered.is_empty() && self.covered.contains(&id) {
            return Ok(Some(BoxStyle {
                display: Display::None,
                ..Default::default()
            }));
        }
        #[cfg(exact_view_that_fits)]
        let Some(apart) = self.stands_apart(id, style) else {
            return Ok(Some(BoxStyle {
                display: Display::None,
                ..Default::default()
            }));
        };
        #[cfg(not(exact_view_that_fits))]
        let apart = false;
        let (policy, padding, _) = style.safe_area_policy();
        let expansion = self.observe_expansion(id, policy);
        let symbol = kind == LayoutKind::Image
            && (exact_core::style_ir::ANDROID_IMAGE_SIZES || self.intrinsic.contains_key(&id))
            && matches!(self.nodes.find(&slot_key(id)), Some(m) if m.text.starts_with("symbol:"));
        if !(kind.is_top_layer()
            || symbol
            || apart
            || expansion.is_some()
            || padding.is_some()
            || style.reads_controller_margins()
            || style.reads_list_margins()
            || is_math
            || exact_layout::OUT_OF_FLOW && self.asides.iter().any(|held| held.id == id))
        {
            return Ok(None);
        }
        let mut solved = self.box_style(kind, style)?;
        // A symbol's natural size is definite, as on a page, so nothing stretches it.
        let symbol = symbol && solved.flex_grow == 0.;
        let auto = |size: &&mut LengthValue| symbol && **size == LengthValue::Auto;
        for size in solved.size.iter_mut().filter(auto) {
            *size = LengthValue::Keyword(SizeKeyword::MaxContent);
        }
        if let Some(edges) = padding {
            for (side, edge) in solved.padding.iter_mut().zip(edges) {
                if edge != 0 {
                    let edge = LayoutUnit::from_raw(edge.into());
                    *side = self.job.add_length(*side, edge, LayoutUnit::ZERO);
                }
            }
        }
        if kind.is_top_layer() {
            self.fit_top_layer(&mut solved, kind, space)?;
        } else if let Some(expansion) = expansion {
            self.expand_box(&mut solved, style, expansion)?;
        }
        if exact_layout::OUT_OF_FLOW {
            self.stand_aside(id, &mut solved);
        }
        #[cfg(exact_view_that_fits)]
        if apart {
            self.stand_as_version(id, &mut solved);
        }
        solved.overflow = Overflow::computed_pair(solved.overflow);
        Ok(Some(solved))
    }

    pub(crate) fn restyle_slot(&mut self, id: SlotId) -> Result<bool, CoreFault> {
        let Some(meta) = self.nodes.find(&slot_key(id)) else {
            return Ok(false);
        };
        let (Some(key), kind, style) = (meta.key, meta.kind, meta.style.clone()) else {
            return Ok(false);
        };
        system_spacing! { let style = self.spaced(id, style); }
        let space = meta.root_space().unwrap_or_default();
        let mut solved = self.solve_uncached(id, kind, &style, space)?;
        if cfg!(exact_grid_solver) && self.tables.is_some() && kind.is_table_part() {
            let mut out = match solved {
                Some(out) => out,
                None => self.box_style(kind, &style)?,
            };
            self.apply_table_style(id, kind, &style, &mut out);
            out.overflow = Overflow::computed_pair(out.overflow);
            solved = Some(out);
        }
        let next = match solved {
            Some(solved) if self.job.tree().style(key) == &solved => return Ok(false),
            Some(solved) => Rc::new(solved),
            None => {
                let next = self.styled_cached(kind, &style, Some(&style))?.1;
                if self.job.tree().style(key) == &*next {
                    return Ok(false);
                }
                next
            }
        };
        self.set_solver_style(key, next);
        Ok(true)
    }

    pub(super) fn styled_cached(
        &mut self,
        kind: LayoutKind,
        style: &ComputedStyle,
        existing: Option<&Rc<ComputedStyle>>,
    ) -> Result<(Rc<ComputedStyle>, Rc<BoxStyle>), CoreFault> {
        // Absolute rows often differ only in the top inset near the end of the style.
        let same = |(k, computed, _): &(LayoutKind, Rc<ComputedStyle>, _)| {
            *k == kind
                && style_candidate(computed, style)
                && computed.padding[0] == style.padding[0]
                && computed.font_size == style.font_size
                && **computed == *style
        };
        let hit = self.styled.iter().rposition(same);
        if let Some(at) = hit.filter(|&at| self.styled.len() - at <= KEPT_STYLES) {
            let (_, computed, solved) = &self.styled[at];
            return Ok((computed.clone(), solved.clone()));
        }
        if self.txn_active && self.styled_before.is_none() {
            self.styled_before = Some(self.styled.clone());
        }
        if let Some(at) = hit {
            self.styled[at..].rotate_left(1);
        } else {
            let mut solved = self.box_style(kind, style)?;
            solved.overflow = Overflow::computed_pair(solved.overflow);
            if self.styled.len() == TURN_STYLES {
                self.styled.remove(0);
            }
            let shared = existing.cloned().unwrap_or_else(|| Rc::new(style.clone()));
            self.styled.push((kind, shared, Rc::new(solved)));
        }
        let (_, computed, solved) = self.styled.last().unwrap();
        Ok((computed.clone(), solved.clone()))
    }

    /// A box's computed style and the solvers' style of it, each shared with the boxes
    /// of its kind styled alike among the last few styled: the rows of a list hold one
    /// of each between them, and a style is converted once.
    pub(super) fn styled(
        &mut self,
        id: SlotId,
        kind: LayoutKind,
        style: &ComputedStyle,
        space: Constraints,
    ) -> Result<(Rc<ComputedStyle>, Rc<BoxStyle>), CoreFault> {
        if let Some(solved) = self.solve_uncached(id, kind, style, space)? {
            return Ok((Rc::new(style.clone()), Rc::new(solved)));
        }
        if kind == LayoutKind::Container && style.position == 2 {
            if let Some(pair) = self.repositioned(id, style)? {
                return Ok(pair);
            }
        }
        self.styled_cached(kind, style, None)
    }
}
