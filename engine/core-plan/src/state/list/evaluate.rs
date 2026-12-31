//! The nodes of a row that the window need not hold.
use super::*;

impl<const DATA: bool, const SELECT: u32> Session<DATA, SELECT> {
    /// None if the row cannot be read.
    pub(super) fn evaluate_row(&self, list: &List, row: usize) -> Option<RenderedChild> {
        let state = self.state.as_ref()?;
        let region = state.region.as_ref()?;
        let refused_style = crate::field::RefusedStyle::default();
        let publish = crate::field::repeated::<SELECT>(
            &self.plan,
            state.columns::<SELECT>(),
            self.styles.as_deref(),
            state.theme.as_ref(),
            region.descriptions,
            state.no_grid,
            &refused_style,
        );
        let program = rows::Program::new::<SELECT>(
            state,
            region.kept_links?,
            region.program::<SELECT>(),
            region.positions,
            &publish,
        );
        let changes = BTreeMap::new();
        let mut image = Image::<DATA>::new(state, &changes);
        let (writes, mut live) = (LocalWrites::new(), Instances::default());
        within(&list.site.frames, &mut image, |scope| {
            list.render(
                Child::Row(row),
                &program,
                &self.plan,
                scope,
                &region.live,
                &writes,
                &mut live,
                MAX_STRING,
                #[cfg(exact_list_selection)]
                None,
            )
        })
        .ok()
    }
}
