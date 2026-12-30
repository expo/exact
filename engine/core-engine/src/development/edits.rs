//! Edits of the design and of the presentation that a running session keeps its state across.
use super::*;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Replace only the design/theme publication of the running plan while preserving state
    /// and mounted node identities. Refuses any structural plan change.
    pub fn replace_design_plan(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.replace_publication(bytes, false)
    }

    /// Apply a Contract save only when all programs retained by the running
    /// session still address the same code and the changed literals can repaint.
    pub fn replace_presentation(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.replace_publication(bytes, true)
    }

    fn replace_publication(&mut self, bytes: &[u8], literals: bool) -> Result<(), String> {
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

    fn publish_design(&mut self, plan: Plan, map: SourceMap) -> Result<(), String> {
        let bytes = plan.encode();
        let locations = Locations::read(&map, &bytes)?;
        self.replace_design_plan(&bytes)?;
        if let Some(dev) = self.inspect.dev.as_mut() {
            dev.locations = Arc::new(locations);
        }
        Ok(())
    }

    pub(crate) fn edit_design_token(
        &mut self,
        name: String,
        value: String,
    ) -> Result<Answered, Verdict> {
        let mut session = self
            .source_map()
            .map_or_else(contract::CompileSession::new, SourceMap::compiler);
        self.replay_design_token(&mut session, &name, &value)
            .map(Answered::Texts)
    }

    pub(super) fn source_map(&self) -> Option<&SourceMap> {
        self.inspect.dev.as_ref()?.map.as_deref()
    }

    /// Replay a design token edit against an explicit [`contract::CompileSession`] (for
    /// staged-overlay replay with no disk mutation).
    pub fn replay_design_token(
        &mut self,
        session: &mut contract::CompileSession,
        name: &str,
        value: &str,
    ) -> Result<Vec<String>, Verdict> {
        let dev = self.inspect.dev.as_ref().ok_or(Verdict::AppRefused)?;
        let entry = dev.directory.join("app.contract");
        let verification = dev.locations.uses.is_none();
        let map = self.source_map();
        // A hostless plan names the web, but was not compiled for it.
        let page = self.plan.page_platform();
        let page = page.filter(|_| !map.is_some_and(SourceMap::hostless));
        // A plan that does not read its page names no platform.
        let target = map.and_then(SourceMap::tested).or(page);
        let target = target.map(str::to_owned);
        session
            .edit_design_token_for_target(
                &entry,
                name,
                value,
                target.as_deref(),
                verification,
                |plan, map| self.publish_design(plan, map),
            )
            .map(|edit| edit.changed_lines())
            .map_err(|_| Verdict::AppRefused)
    }
}
