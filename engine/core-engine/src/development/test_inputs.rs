//! The clock and the preferences that an authored test sets.
use super::*;

impl CoreEngine {
    /// Run one clock input. A virtual seek gives the host a chance to answer
    /// released work before advancing beyond that deadline.
    pub fn test_clock(&mut self, step: TestClock) -> Result<Option<TestClock>, String> {
        use exact_core_plan::TIMER_FIRE_LIMIT;
        let refused = "the Contract test's Clock was refused";
        let split = || {
            format!("The clock step exceeded the limit of {TIMER_FIRE_LIMIT} timer fires. Split the advance into smaller `clock +N` steps.")
        };
        let now = self.now_ms();
        let (by, seek) = match step {
            TestClock::Advance(ms) => (ms, Some((now + ms, 0))),
            TestClock::Resume { until_ms, fired } if fired <= TIMER_FIRE_LIMIT => {
                (until_ms - now, Some((until_ms, fired)))
            }
            TestClock::Resume { .. } => return Err(split()),
            TestClock::RealSlice(ms) => (ms, None),
        };
        // Stop where the sequence needs a turn, even with an app timer due after it.
        let wake = seek.and_then(|(until_ms, _)| self.sequence_wake(now, until_ms));
        let by = wake.map_or(by, |at| at - now);
        let input = Event::Clock { by_ms: Some(by) };
        if self.posted_len() != 0 || self.post(input) != Verdict::Queued {
            return Err(refused.into());
        }
        let start = self.log.turns.len();
        self.timing.seek = seek.map(|(until_ms, fired)| (wake.unwrap_or(until_ms), fired));
        let verdict = self.run();
        self.timing.seek = None;
        let turns = &self.log.turns[start..];
        // A pause or budget refusal has no final cutoff turn. Every recorded
        // clock turn in that batch is a fire, including those with zero delta.
        let fired = seek.map_or(0, |(_, fired)| fired) + turns.len();
        let turn = turns.iter().find(|t| t.verdict == verdict);
        let named = turn.and_then(|t| self.detail(t.index)?.refusal.clone());
        if verdict == Verdict::AppRefused {
            return Err(named.unwrap_or_else(|| refused.into()));
        }
        if verdict == Verdict::CommitRefused {
            if turn.is_some() {
                return Err(named.unwrap_or_else(|| verdict.fix().into()));
            }
            if fired == TIMER_FIRE_LIMIT {
                if let Some((name, task, count)) = self
                    .session
                    .as_ref()
                    .and_then(Session::pending_component_timer)
                {
                    return Err(format!(
                        "The clock reached {TIMER_FIRE_LIMIT} fires with `{name}.{task}` still due ({count} mounted instances). Gate the task with `when` or stagger its deadlines."
                    ));
                }
                return Err(split());
            }
        }
        if verdict != Verdict::Accepted {
            return Err(refused.into());
        }
        Ok(seek.and_then(|(until_ms, _)| {
            (self.now_ms() < until_ms).then_some(TestClock::Resume { until_ms, fired })
        }))
    }

    /// Preserve the live viewport and unrelated host facts across authored changes.
    pub fn test_preference(&mut self, name: &str, value: &str) -> Verdict {
        use exact_plan_analysis::viewport::{Hover, Pointer, Preferences};
        let mut sample = self.viewport_sample();
        if let Some(target) = name.strip_prefix("reserved-regions.") {
            return self.test_reserved_regions(target, value);
        }
        let mut media = Preferences::from_bits(sample.preferences);
        let before = media.bits();
        match (name, value) {
            ("prefers-reduced-motion", "reduce" | "no-preference") => {
                media.reduced_motion = value == "reduce"
            }
            ("prefers-color-scheme", "dark" | "light") => media.dark = value == "dark",
            ("pointer", "coarse" | "fine") => {
                (media.pointer, media.hover) = match value {
                    "coarse" => (Pointer::Coarse, Hover::None),
                    _ => (Pointer::Fine, Hover::Hover),
                };
            }
            ("root-font-size", size) => {
                let Ok(font) = size.strip_suffix("px").unwrap_or(size).parse() else {
                    return Verdict::AppRefused;
                };
                sample.font = font;
            }
            ("visibility-state", "hidden" | "visible") => {
                let mut page = self.window_page();
                let hidden = value == "hidden";
                if page.hidden == hidden && page.has_focus != hidden {
                    return Verdict::Idle;
                }
                page.hidden = hidden;
                page.has_focus = !hidden;
                let verdict = self.update_host_facts(|facts| facts.window_page = Some(page));
                // This is no turn, and a hidden page stops the sequence at once.
                return self.record_sequence(verdict, &mut Vec::new());
            }
            ("exactActivities", json) => return self.set_activities(false, Some(json)),
            (exact_plan::PLACED_WIDGETS, json) => {
                use exact_core_plan::host_facts::{literal_target, placed_widgets};
                let plan = self.plan();
                let rows = plan.resources.iter();
                let rows = rows.filter(|row| plan.str(row.source) == name);
                let kinds = rows.filter_map(|row| literal_target(plan, row).map(placed_widgets));
                let kinds: Vec<_> = kinds.collect();
                return self.update_host_facts(|facts| {
                    let answers = kinds.into_iter().map(|kind| (kind, json.to_owned()));
                    facts.surfaces.extend(answers);
                });
            }
            _ => return Verdict::AppRefused,
        }
        // The sample also carries pane flags outside the media bit field.
        sample.preferences ^= before ^ media.bits();
        self.resize_with_sample(sample)
    }
}
