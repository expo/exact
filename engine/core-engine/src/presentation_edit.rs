use super::*;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Apply a Contract save only when all programs retained by the running
    /// session still address the same code and the changed literals can repaint.
    pub fn replace_presentation(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.replace_publication(bytes, true)
    }

    pub(super) fn replace_publication(
        &mut self,
        bytes: &[u8],
        literals: bool,
    ) -> Result<(), String> {
        let plan = Plan::decode(bytes).map_err(|e| e.to_string())?;
        // Development tables use the exact compiler publication as their identity.
        let shared = exact_core_plan::PlanRef::new(plan);
        let admitted = Admitted::<DATA, SELECT>::new(shared.clone(), *self.admitted.links())?;
        let mut sites =
            publication::Sites::new(shared.clone(), admitted.used(), *self.admitted.links())?;
        sites.back_guards = self.view.sites.back_guards;
        #[cfg(exact_native)]
        if self.authored_test() {
            sites.dialogs = false;
        }
        sites.drawn_bars = self.view.sites.drawn_bars;
        #[cfg(exact_canvas_images)]
        {
            sites.portable_symbols = self.view.sites.portable_symbols;
        }
        {
            let session = self.session.as_mut().ok_or("open the app before editing")?;
            let links = *self.admitted.links();
            let roots = &self.view.sites.roots;
            if literals {
                let edit = exact_core_plan::presentation::literals::Edit::prepare_save::<SELECT>(
                    self.plan.clone(),
                    shared.clone(),
                    links,
                )?;
                session.apply_presentation(edit, links, roots)?;
            } else {
                session.replace_design_plan(shared.clone(), links, roots)?;
            }
        }
        sites.roots = core::mem::take(&mut self.view.sites.roots);
        self.plan = shared;
        self.admitted = admitted;
        self.view.sites = sites;
        self.view.last = None;
        self.view.status.changed(true);
        Ok(())
    }
}
