use crate::events::reach::EdgeMargin;

#[derive(Clone, Copy)]
pub(crate) struct Window {
    pub pitch: f64,
    pub port: Option<f64>,
    pub document: bool,
    pub measured: bool,
    pub(super) padded: bool,
    pub pins: bool,
    pub(super) keep: Option<exact_plan::Code>,
    pub(super) estimate: Option<exact_plan::Code>,
    pub end: bool,
    pub start: bool,
    pub scroll: bool,
    pub fragments: bool,
    pub(super) patch_items: bool,
    pub(super) fragment_children: bool,
    pub edge_margin: bool,
    pub(super) margin: Option<EdgeMargin>,
    pub lazy: bool,
    pub recycle: bool,
    pub item_only_key: bool,
    pub row_root: usize,
}

// Each flag records whether any selected window needs the feature.
// Keep the per-window predicate and the cross-document union together.
macro_rules! window_flags {
    ($window:ident, $($vis:vis $field:ident => $value:expr,)+) => {
        #[derive(Default, Clone, Copy)]
        pub(crate) struct Selection {
            $($vis $field: bool,)+
            pub reach: bool,
            pub margin: Option<EdgeMargin>,
            pub page_items_indexed: Option<bool>,
            pub lazy: bool,
            pub recycle: bool,
        }

        impl Selection {
            pub(crate) fn enabled(self) -> bool {
                self.proven || self.estimated
            }

            pub(super) fn include_flags(&mut self, $window: Window) {
                $(self.$field |= $value;)+
            }

            pub(crate) fn merge_from(&mut self, other: &Self) {
                $(self.$field |= other.$field;)+
                self.reach |= other.reach;
                self.margin = self.margin.or(other.margin);
                self.page_items_indexed = self.page_items_indexed.or(other.page_items_indexed);
                self.lazy |= other.lazy;
                self.recycle |= other.recycle;
            }
        }
    };
}

window_flags! {
    window,
    pub(super) document => window.document,
    pub(super) element => !window.document,
    pub(super) proven => !window.measured,
    pub(super) estimated => window.measured,
    pub(super) measured_document => window.measured && window.document,
    pub(super) measured_element => window.measured && !window.document,
    pub(super) padded => window.padded,
    pub(super) pins => window.pins,
    pub(super) keep => window.keep.is_some(),
    pub(super) resize_pitch => window.estimate.is_some(),
    pub(super) unpinned => !window.pins,
    pub measured_reach => (window.start || window.end) && window.measured,
    pub measured_end => window.end && window.measured,
    pub(super) start => window.start,
    pub(super) end => window.end,
    pub scroll => window.scroll,
    pub(crate) fragments => window.fragments,
    pub(crate) patch_items => window.patch_items,
    pub(super) literal_items => !window.patch_items,
    pub(super) fragment_children => window.fragment_children,
    pub edge_margin => window.edge_margin,
    pub(super) no_edge_margin => !window.edge_margin,
    pub(super) no_recycle => !window.recycle,
}
