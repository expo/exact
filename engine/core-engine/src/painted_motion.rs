//! The paint declarations of one node, for a host that samples motion itself.
use crate::CoreEngine;
use exact_core_plan::paint::PaintInputs;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// The declaration of a mounted node, and what it asks of a box of this size, if it asks for
    /// anything. The caller reads the text of a list with [`Self::painted_style`].
    pub fn painted_motion(
        &self,
        node: u32,
        size: [f32; 2],
    ) -> Option<(u32, Option<PaintInputs<'_>>)> {
        let (session, slot) = self.mounted_node(node)?;
        let sites = &self.view.sites;
        let (_, site) = sites
            .authored(slot)
            .or_else(|| sites.repeated_site(session.display_site(slot).0?))?;
        let row = session.reader().get(slot)?;
        let paint = session.style_reader().paint(site.declaration, &row, size);
        Some((site.declaration, paint))
    }

    /// The value that a style of a mounted node has now.
    pub fn painted_style(
        &self,
        node: u32,
        style: exact_core_plan::vocab::StyleId,
    ) -> Option<exact_plan::Value> {
        let (session, slot) = self.mounted_node(node)?;
        session.mounted_style(slot, style)
    }
}
