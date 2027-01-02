//! When an outstanding request has taken as long as its source allows (LLP 1162.002).
#[cfg(exact_timeouts)]
use super::*;

/// A deadline met later than this found the process stopped, so its reply may be waiting in
/// the system. It then gets `GRACE_MS`, once.
const LATE_MS: f64 = 100.;
const GRACE_MS: f64 = 1000.;

/// When one request ends.
pub struct RequestDeadline {
    pub at: f64,
    extended: bool,
}

impl RequestDeadline {
    pub fn new(at: f64) -> Self {
        Self {
            at,
            extended: false,
        }
    }

    /// Whether the request ends now. A deadline a running clock met late moves instead.
    pub fn ends(&mut self, now: f64, running: bool) -> bool {
        let moves = running && !self.extended && now - self.at > LATE_MS;
        if moves {
            self.extended = true;
            self.at = now + GRACE_MS;
        }
        !moves
    }
}

/// A row outlives its request until the next limited request leaves.
#[cfg(exact_timeouts)]
#[derive(Default)]
pub(super) struct Limits(Vec<(u64, RequestDeadline)>);

#[cfg(exact_timeouts)]
impl Limits {
    /// Count the limit of `work` from `now`, if its source has one.
    pub fn start<T>(&mut self, ticket: u64, work: &Work, now: f64, live: &FastMap<u64, T>) {
        let Work::Http(work) = work else { return };
        let Some(ms) = work.timeout else { return };
        self.0.retain(|(ticket, _)| live.contains_key(ticket));
        self.0
            .push((ticket, RequestDeadline::new(now + f64::from(ms))));
    }

    pub fn due(&self, live: impl Fn(u64) -> bool) -> Option<(f64, Due)> {
        (self.0.iter().filter(|(ticket, _)| live(*ticket)))
            .map(|(ticket, deadline)| (deadline.at, Due::Timeout(*ticket)))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
    }

    /// Whether the request `ticket` ends now.
    pub fn ends(&mut self, ticket: u64, now: f64, running: bool) -> bool {
        let row = self.0.iter_mut().find(|row| row.0 == ticket);
        row.is_some_and(|(_, deadline)| deadline.ends(now, running))
    }
}
