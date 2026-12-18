//! Window launch, reload and retargeting (LLP 1030.004, LLP 1212.003 D1).
use super::{time, CoreEngine, DataSource, Engine, Router, Runner, Verdict};

pub(super) fn open(
    engine: &mut CoreEngine,
    url: &str,
    carried_router: Option<Router>,
) -> Result<(), String> {
    if engine
        .plan()
        .resources
        .iter()
        .any(|r| engine.plan().str(r.source) == exact_plan::page::SOURCE)
    {
        engine.set_window_name(time::launch_window_name());
    }
    engine.set_rooted(time::launch_rooted());
    engine.open(url).map_err(|e| format!("{e:?}"))?;
    if let Some(router) = carried_router {
        let v = engine.set_committed_router(router);
        if v != Verdict::Accepted {
            return Err(format!("carried router refused: {v:?}"));
        }
    }
    Ok(())
}

impl<D: DataSource> Runner<D> {
    pub fn host_root(&mut self, location: &str) -> Result<Option<()>, String> {
        let Some(current) = self.engine.committed_router() else {
            return Ok(None);
        };
        let Ok(url) = exact_core_route::canonical_url(self.plan(), Some(location)) else {
            return Ok(None);
        };
        let table = exact_core_route::route_table(self.plan());
        let (next, refusal) = exact_route::root(&table, current, &url);
        if let Some(refusal) = refusal {
            return Err(refusal.message);
        }
        let verdict = self.engine.set_committed_router(next);
        if verdict != Verdict::Accepted {
            return Err(format!("host root refused: {verdict:?}"));
        }
        self.engine.push_log(format!("host root {url}"));
        self.ahead = None;
        self.refresh();
        Ok(Some(()))
    }
}
