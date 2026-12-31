//! Where the runs of a text stand that have something under their letters, for a renderer that draws it
//! itself (LLP 1172.023.007 D4).
use super::*;
use exact_core::SlotId;
use exact_scene::run_boxes::{append, Run, END, START};

impl<const SELECT: u32> Sites<SELECT> {
    /// Writes them after the lines of the text. A run whose background shows later is among them, because
    /// its text is not published again then.
    pub(super) fn run_boxes(
        &self,
        core: &exact_core_plan::paint::Reader<'_>,
        text: SlotId,
        wire: &mut String,
    ) -> Result<(), String> {
        let paints = |run| {
            let site = self.site(core, run);
            site.is_some_and(|(_, site)| {
                let node = self.plan.node(exact_plan::NodesId(site.declaration));
                exact_core_plan::pill(&self.plan, &node)
            })
        };
        let runs = core.run_fragments(text, &paints).map_err(fault)?;
        let runs = runs.into_iter().filter_map(|(run, pieces)| {
            let pieces = pieces.iter().map(|piece| {
                let [x, y, width, height] =
                    [piece.x, piece.y, piece.width, piece.height].map(|side| (side * 64.) as i32);
                let ends = [(piece.start, START), (piece.end, END)];
                let ends = ends.iter().filter(|end| end.0).map(|end| end.1).sum();
                [x, y, width, height, ends]
            });
            Some((core.reader().number(run)?, pieces.collect()))
        });
        append(wire, &runs.collect::<Vec<Run>>());
        Ok(())
    }
}
