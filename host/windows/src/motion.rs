//! The transitions of a page, sampled for each frame that its window shows (LLP 1271.005 D5).
use crate::{reads::Host, Sources};
use display::{host::motion::Motion, paint::Effect};
use std::time::{Duration, Instant};

pub(crate) struct Player {
    motion: Motion,
    /// Milliseconds since the window opened.
    clock: Box<dyn Fn() -> f64>,
    /// The time of the last sample.
    at: f64,
    /// When something can look different. Nothing at rest.
    change: Option<f64>,
    /// An action ran at the end of a motion. It can have started one that is over at once, whose
    /// answer goes with the next sample, so that a chain of them leaves time for input.
    answered: bool,
    /// How long the display shows a frame, in milliseconds.
    frame: f64,
    still: bool,
}

impl Player {
    pub fn of(plan: &exact_plan::Plan) -> Result<Option<Box<Self>>, String> {
        let start = Instant::now();
        let player = |motion| Self {
            motion,
            clock: Box::new(move || start.elapsed().as_secs_f64() * 1000.),
            at: 0.,
            change: None,
            answered: false,
            frame: 1000. / 60.,
            still: false,
        };
        Ok(Motion::of(plan, |_| Ok(()))?.map(|motion| Box::new(player(motion))))
    }

    pub fn effect(&self, node: u32) -> Effect {
        self.motion.effect(node)
    }

    fn still(&mut self, still: bool) {
        if std::mem::replace(&mut self.still, still) != still {
            self.motion.still(still);
            self.change = Some(self.at);
        }
    }

    /// The time of the next sample, at least one frame of the display after the last.
    fn next(&self) -> Option<f64> {
        let change = if self.answered {
            Some(self.at)
        } else {
            self.change
        };
        change.map(|at| at.max(self.at + self.frame))
    }

    /// Read what the page has become, or with `timed` where its motion is by now. Whether the
    /// frame then differs. A layout pixel is `density` pixels of the window.
    pub fn follow<C: Sources>(
        &mut self,
        host: &Host<C>,
        density: (f32, f32),
        timed: bool,
    ) -> Result<bool, String> {
        let now = (self.clock)().max(self.at);
        let due = timed && self.next().is_some_and(|at| at <= now);
        if !due && !host.stale() {
            return Ok(false);
        }
        self.at = now;
        self.motion.advance(now)?;
        let moved = self.motion.follow(host, density)?;
        self.change = self.motion.next_change();
        Ok(moved)
    }

    /// Run the actions that wait for a motion that the shown frame has ended.
    pub fn finish<C: Sources>(&mut self, host: &mut Host<C>) -> Result<bool, String> {
        self.answered = self.motion.finish(host)?;
        Ok(self.answered)
    }
}

impl<C: Sources> crate::Display<C> {
    /// Take the time of the page's motion from `clock`, in milliseconds that never go back.
    pub fn motion_clock(&mut self, clock: impl Fn() -> f64 + 'static) {
        if let Some(player) = &mut self.view.motion {
            player.clock = Box::new(clock);
        }
    }

    /// Follow the person's wish for less motion. A `hidden` window plays none either, so that
    /// an action that waits for the end of a motion runs.
    pub fn reduce_motion(&mut self, reduced: bool, hidden: bool) -> Result<(), String> {
        if let Some(player) = &mut self.view.motion {
            player.still(reduced || hidden);
        }
        self.host.follow_motion(reduced)
    }

    /// How long until the page needs another frame, on a display that shows each one for `frame`
    /// milliseconds. Nothing at rest.
    pub fn motion_due(&mut self, frame: impl FnOnce() -> f64) -> Option<Duration> {
        let player = self.view.motion.as_mut()?;
        player.next()?;
        player.frame = frame();
        let wait = (player.next()? - (player.clock)()).max(0.);
        Some(Duration::from_secs_f64(wait / 1000.))
    }
}
