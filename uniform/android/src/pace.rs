//! Which refresh of the screen shows a frame. All times are nanoseconds of the system's monotonic clock.

/// The refresh that a frame is for.
#[derive(Clone, Copy)]
pub struct Due {
    /// From when the window system may show the frame, or 0 for at once.
    pub from: i64,
    /// Until when the window system has to have it.
    pub by: i64,
    /// How long a refresh is.
    pub refresh: i64,
}

/// Gives each frame a refresh of its own. Of two frames that are due in the same one the window system
/// shows only the newer, so a frame that is in time would take the place of a late one before it.
#[derive(Default)]
pub struct Pace {
    /// From when the next frame may show.
    next: i64,
}

impl Pace {
    /// From when a frame may show that the window system gets at `now`.
    pub fn show(&mut self, due: Due, now: i64) -> i64 {
        if due.from == 0 {
            self.next = 0;
            return 0;
        }
        let refreshes = |time: i64| time as f64 / due.refresh.max(1) as f64;
        // The nearest refresh, as the length of one is not exact.
        let waits = refreshes(self.next - due.from).round().max(0.) as i64;
        let late = refreshes(now - due.by).ceil().max(0.) as i64;
        self.next = due.from + (waits.max(late) + 1) * due.refresh;
        due.from + waits * due.refresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn due(from: i64) -> Due {
        Due {
            from,
            by: from - 11,
            refresh: 10,
        }
    }

    /// At which refresh each frame may show and shows, of frames that start one refresh of 10 apart and
    /// are given to the window system so long after their start. A frame has 7 for that, and is for the
    /// second refresh after its start.
    fn shown(took: &[i64]) -> Vec<[i64; 2]> {
        let mut pace = Pace::default();
        let frame = |(at, took): (usize, &i64)| {
            let start = 1000 + at as i64 * 10;
            let from = pace.show(due(start + 18), start + took);
            let first = start + 20 + (took - 7 + 9).div_euclid(10).max(0) * 10;
            let refresh = |time: i64| (time - 1000 + 9) / 10 - 2;
            [refresh(from), refresh(first.max(from))]
        };
        took.iter().enumerate().map(frame).collect()
    }

    #[test]
    fn a_frame_in_time_has_the_refresh_that_it_is_for() {
        assert_eq!(shown(&[2, 6, 7, 1]), [[0, 0], [1, 1], [2, 2], [3, 3]]);
    }

    #[test]
    fn a_frame_after_a_late_one_waits_for_the_next_refresh() {
        // The second is late by one refresh, and those after it are in time.
        assert_eq!(shown(&[2, 9, 3, 3]), [[0, 0], [1, 2], [3, 3], [4, 4]]);
        // Two late ones do not add up.
        assert_eq!(shown(&[9, 9, 3]), [[0, 1], [2, 2], [3, 3]]);
        assert_eq!(shown(&[25, 3]), [[0, 2], [3, 3]]);
    }

    #[test]
    fn a_pause_ends_the_wait() {
        let mut pace = Pace::default();
        assert_eq!(pace.show(due(1000), 992), 1000);
        assert_eq!(pace.show(due(1010), 995), 1020);
        assert_eq!(pace.show(due(1050), 1035), 1050);
    }

    #[test]
    fn refreshes_that_vary_do_not_add_up() {
        let mut pace = Pace::default();
        for at in 0..1000 {
            // Each refresh is a little shorter than it is said to be.
            let from = 5000 + at * 99;
            let due = Due {
                from,
                by: from - 110,
                refresh: 100,
            };
            assert_eq!(pace.show(due, from - 150), from);
        }
    }

    #[test]
    fn a_frame_for_at_once_waits_for_none() {
        let mut pace = Pace::default();
        assert_eq!(pace.show(due(1000), 1020), 1000);
        assert_eq!(pace.show(Due { from: 0, ..due(0) }, 1021), 0);
        assert_eq!(pace.show(due(1010), 995), 1010);
    }

    #[test]
    fn a_host_that_knows_no_refresh_shows_each_frame_at_once() {
        let mut pace = Pace::default();
        let due = Due {
            from: 1,
            by: i64::MAX,
            refresh: 0,
        };
        assert_eq!([1, 2, 3].map(|now| pace.show(due, now)), [1; 3]);
    }
}
