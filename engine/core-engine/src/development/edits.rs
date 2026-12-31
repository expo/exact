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
