//! The paint declarations of one node, for a host that samples motion itself.
use crate::CoreEngine;
use exact_core_plan::paint::PaintInputs;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// The declaration of a mounted node, and what it asks of a box of this size. A fixed
    /// `transition` is only in the declaration.
    pub fn painted_motion(&self, node: u32, size: [f32; 2]) -> Option<(u32, PaintInputs<'_>)> {
        let (session, slot) = self.mounted_node(node)?;
        let sites = &self.view.sites;
        let (_, site) = sites
            .authored(slot)
            .or_else(|| sites.repeated_site(session.display_site(slot).0?))?;
        let row = session.reader().get(slot)?;
        let paint = session.style_reader().paint(site.declaration, &row, size)?;
        Some((site.declaration, paint))
    }
}
