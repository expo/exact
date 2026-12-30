//! The virtual MIDI ports of an authored test (LLP 1125 D6 to D9): the clock that an input
//! delivers, and a record of the notes and the clock that a sequence sends. Nothing opens a
//! device.
use super::clock::{Follow, Heard};
use super::segment::Segment;
use exact_core_plan::host_facts::MidiPorts;

#[cfg(test)]
#[path = "midi_tests.rs"]
mod tests;

type Failure = &'static str;

/// How long before its time a host hands a message to its output, ms. What is handed plays.
pub(super) const HOLD: f64 = 50.;
/// The longest a host holds clock ticks before it delivers them, ms.
pub(crate) const BATCH: f64 = 50.;
/// The most packets in one delivery.
pub(crate) const PACKETS: usize = 64;
/// The most messages that one test records.
const MESSAGES: usize = 65536;
/// The most ports of one direction.
const PORTS: usize = 128;
const TIMING_CLOCK: u8 = 0xf8;
const START: u8 = 0xfa;
const STOP: u8 = 0xfc;

/// What a step sends beside its sound.
#[derive(Clone, PartialEq)]
pub(super) struct Note {
    pub(super) output: String,
    pub(super) key: u8,
    pub(super) velocity: u8,
    pub(super) channel: u8,
    pub(super) beats: f64,
}

/// A hit's beat and its step.
pub(super) type Place = (f64, u32);

#[derive(Clone, PartialEq)]
enum Part {
    On(Place),
    /// With the time of its note-on, and its own where no later note of its key cuts it short.
    Off(f64, f64),
    /// By its number, 24 to a beat.
    Tick(i64),
    Start,
    Stop,
}

#[derive(Clone)]
struct Message {
    at: f64,
    port: String,
    bytes: Vec<u8>,
    part: Part,
}

/// The clock that a sequence sends.
#[derive(Clone)]
struct Sender {
    port: String,
    /// The next tick.
    tick: i64,
    started: bool,
    /// No tick is sent before this time: the port has the end of an earlier clock.
    floor: f64,
}

#[derive(Clone)]
pub(crate) struct Midi {
    pub(crate) ports: MidiPorts,
    /// What a request for access answers.
    answer: &'static str,
    sent: Vec<Message>,
    /// How many of `sent` the last retraction left.
    kept: usize,
    sender: Option<Sender>,
    pub(super) follow: Option<Follow>,
    /// What the followed clock has said since the last fill.
    pub(super) heard: Vec<Heard>,
    /// Where the hits of a followed sequence are issued to, ms.
    pub(super) horizon: f64,
    /// The hits of a followed sequence from one beat behind its clock on, with their times. A new
    /// anchor moves the beats that it finds here only after the hold.
    pub(super) issued: Vec<(Place, f64)>,
}

impl Default for Midi {
    fn default() -> Self {
        Self::new(MidiPorts {
            access: "prompt",
            inputs: Vec::new(),
            outputs: Vec::new(),
        })
    }
}

fn connected(ports: &[(String, bool)], id: &str) -> bool {
    ports.iter().any(|(name, on)| name == id && *on)
}

impl Midi {
    fn new(ports: MidiPorts) -> Self {
        Self {
            ports,
            answer: "granted",
            sent: Vec::new(),
            kept: 0,
            sender: None,
            follow: None,
            heard: Vec::new(),
            horizon: 0.,
            issued: Vec::new(),
        }
    }

    /// The same ports for the next session, with nothing sent or heard.
    pub(crate) fn reopened(self) -> Self {
        Self {
            answer: self.answer,
            ..Self::new(self.ports)
        }
    }

    /// Sets what a request answers and which ports are connected. A port that is no longer named
    /// stays listed as disconnected.
    pub(crate) fn prefer(
        &mut self,
        state: Option<&str>,
        inputs: Option<&[String]>,
        outputs: Option<&[String]>,
    ) -> Result<(), Failure> {
        const STATES: [&str; 4] = ["prompt", "granted", "denied", "unavailable"];
        let access = match state {
            Some(state) => STATES.into_iter().find(|word| *word == state),
            None => None,
        };
        if state.is_some() && access.is_none() {
            return Err("midi.state is prompt, granted, denied or unavailable");
        }
        for names in [inputs, outputs].into_iter().flatten() {
            let mut each = names.iter().enumerate();
            if names.len() > PORTS
                || each.any(|(i, name)| name.is_empty() || names[..i].contains(name))
            {
                return Err("MIDI ports are up to 128 different names");
            }
        }
        if let Some(access) = access {
            self.answer = access;
            self.ports.access = access;
        }
        let lists = [
            (inputs, &mut self.ports.inputs),
            (outputs, &mut self.ports.outputs),
        ];
        for (names, ports) in lists {
            let Some(names) = names else { continue };
            let gone = core::mem::take(ports).into_iter();
            let gone = gone.filter(|(name, _)| !names.contains(name));
            *ports = (names.iter().map(|name| (name.clone(), true)))
                .chain(gone.map(|(name, _)| (name, false)))
                .take(PORTS)
                .collect();
        }
        Ok(())
    }

    pub(crate) fn request(&mut self) {
        self.ports.access = self.answer;
    }

    fn input(&self, id: &str) -> bool {
        self.ports.access == "granted" && connected(&self.ports.inputs, id)
    }

    pub(super) fn output(&self, id: &str) -> bool {
        self.ports.access == "granted" && connected(&self.ports.outputs, id)
    }

    /// Ends a run: what it sent and issued is no beat of the next one.
    pub(super) fn end_run(&mut self) {
        for m in &mut self.sent {
            if let Part::On((beat, _)) = &mut m.part {
                *beat = f64::NEG_INFINITY;
            }
        }
        self.issued.clear();
    }

    /// Follows no clock.
    pub(super) fn unfollow(&mut self) {
        self.follow = None;
        self.heard.clear();
        self.issued.clear();
    }

    /// Checks the ports of `clock=` and `clockOut=`.
    pub(super) fn check(&self, clock: &str, clock_out: &str) -> Result<(), Failure> {
        if !clock.is_empty() && !clock_out.is_empty() {
            return Err("A sequence that follows a MIDI clock sends none: drop `clockOut=`");
        }
        if !clock.is_empty() && !self.input(clock) {
            return Err("`clock=` names no connected MIDI input; connect it with `prefer midi.state granted midi.inputs`");
        }
        if !clock_out.is_empty() && !self.output(clock_out) {
            return Err("`clockOut=` names no connected MIDI output; connect it with `prefer midi.state granted midi.outputs`");
        }
        Ok(())
    }

    /// Whether a message was sent and not taken back.
    pub(crate) fn sent(&self, port: &str, bytes: &[u8], at: Option<f64>) -> bool {
        self.sent.iter().any(|m| {
            m.port == port && m.bytes == bytes && at.is_none_or(|at| (at - m.at).abs() < 1e-6)
        })
    }

    fn push(&mut self, port: &str, bytes: Vec<u8>, at: f64, part: Part) -> Result<(), Failure> {
        if self.sent.len() >= MESSAGES {
            return Err("a test records at most 65536 MIDI messages; split it");
        }
        self.sent.push(Message {
            at,
            port: port.into(),
            bytes,
            part,
        });
        Ok(())
    }

    /// Sends the note of the hit at `place`. At an edit at `edit`, one that is handed already
    /// is not sent again.
    pub(super) fn note(
        &mut self,
        note: &Note,
        place: Place,
        (on, off): (f64, f64),
        edit: Option<f64>,
    ) -> Result<(), Failure> {
        let key = |status| vec![status | note.channel, note.key];
        let (mut start, mut end) = (key(0x90), key(0x80));
        // An edit can move a step to another place in its track, so its key tells it too.
        let handed = |m: &Message, now| {
            let Part::On((beat, step)) = m.part else {
                return false;
            };
            let same = step == place.1 || m.port == note.output && m.bytes.starts_with(&start);
            m.at >= now && beat == place.0 && same
        };
        let mut kept = self.sent.iter().take(self.kept);
        if edit.is_some_and(|now| kept.any(|m| handed(m, now))) {
            return Ok(());
        }
        start.push(note.velocity);
        end.push(0);
        // The same key sounds once: its earlier note ends where this one begins.
        for m in &mut self.sent {
            let cut = matches!(m.part, Part::Off(began, _) if began <= on) && m.at > on;
            if cut && m.port == note.output && m.bytes == end {
                m.at = on;
            }
        }
        self.push(&note.output, start, on, Part::On(place))?;
        let off = off.max(on);
        self.push(&note.output, end, off, Part::Off(on, off))
    }

    /// Takes back what is not handed at `now`, except the end of a note that is. A `stop` brings
    /// that forward; else it is where it was before the notes that are taken back cut it short.
    pub(super) fn retract(&mut self, now: f64, stop: bool) {
        let held = now + HOLD;
        self.sent.retain_mut(|m| match m.part {
            _ if m.at <= held => true,
            Part::Off(on, off) if on <= held => {
                m.at = if stop { now.max(on) } else { off };
                true
            }
            Part::On(_) | Part::Off(..) => false,
            _ => true,
        });
        self.retract_clock(held);
        if stop {
            self.stop_clock(now);
        }
        self.kept = self.sent.len();
    }

    fn retract_clock(&mut self, held: f64) {
        let Some(sender) = &mut self.sender else {
            return;
        };
        self.sent.retain(|m| {
            match m.part {
                _ if m.at <= held => return true,
                Part::Tick(tick) => sender.tick = sender.tick.min(tick),
                Part::Start => sender.started = false,
                _ => return true,
            }
            false
        });
    }

    /// Ends the clock with Stop, once every tick that is handed has gone.
    fn stop_clock(&mut self, now: f64) {
        self.retract_clock(now + HOLD);
        let Some(sender) = self.sender.take().filter(|sender| sender.started) else {
            return;
        };
        let ticks = self.sent.iter();
        let ticks = ticks.filter(|m| matches!(m.part, Part::Tick(_)) && m.port == sender.port);
        let at = ticks.map(|m| m.at).fold(now, f64::max);
        // A full record still ends its clock.
        self.sent.push(Message {
            at,
            port: sender.port,
            bytes: vec![STOP],
            part: Part::Stop,
        });
    }

    /// Sends the clock to `port`, or to none if that is empty. A clock that has another port
    /// goes on there from its next tick; one that begins does so from tick `first`.
    pub(super) fn clock_to(&mut self, port: &str, first: f64, now: f64) {
        if self.sender.as_ref().map_or("", |sender| &sender.port) == port {
            return;
        }
        self.retract_clock(now + HOLD);
        let tick = self.sender.as_ref().map_or(first as i64, |s| s.tick);
        self.stop_clock(now);
        if port.is_empty() {
            return;
        }
        let floor = self.sent.iter().rev().find_map(|m| match m.part {
            _ if m.port != port => None,
            Part::Stop => Some(m.at),
            // Its clock was taken back before Start, so it has no Stop.
            Part::Tick(_) => Some(m.at.next_up()),
            _ => None,
        });
        self.sender = Some(Sender {
            port: port.into(),
            tick,
            started: false,
            floor: floor.unwrap_or(0.),
        });
    }

    /// Sends the clock's ticks up to `end`, with Start before the first one from beat 0 on.
    pub(super) fn ticks(&mut self, anchor: Segment, end: f64) -> Result<(), Failure> {
        let Some(mut sender) = self.sender.take() else {
            return Ok(());
        };
        let result = self.send_ticks(&mut sender, anchor, end);
        self.sender = Some(sender);
        result
    }

    fn send_ticks(
        &mut self,
        sender: &mut Sender,
        anchor: Segment,
        end: f64,
    ) -> Result<(), Failure> {
        loop {
            let at = anchor.time(sender.tick as f64 / 24.);
            if at >= end {
                return Ok(());
            }
            if at >= sender.floor {
                if !sender.started && sender.tick >= 0 {
                    self.push(&sender.port, vec![START], at, Part::Start)?;
                    sender.started = true;
                }
                let tick = Part::Tick(sender.tick);
                self.push(&sender.port, vec![TIMING_CLOCK], at, tick)?;
            }
            sender.tick += 1;
        }
    }

    /// Hears clock messages that `input` stamped, in order, up to `now`.
    pub(crate) fn receive(
        &mut self,
        input: &str,
        now: f64,
        packets: &[(f64, Vec<u8>)],
    ) -> Result<(), Failure> {
        if !self.input(input) {
            return Err("The MIDI input is not connected");
        }
        let follow = self.follow.as_mut().filter(|f| f.input == input);
        let follow = follow.ok_or("No sequence follows this MIDI input (`clock=`)")?;
        let mut last = follow.last;
        for (at, bytes) in packets {
            if !(last..=now).contains(at) {
                return Err("MIDI messages arrive in the order of their times");
            }
            if !matches!(
                bytes[..],
                [TIMING_CLOCK | START..=STOP] | [0xf2, 0..=127, 0..=127]
            ) {
                return Err(
                    "A test delivers only MIDI clock, Start, Continue, Stop and Song Position",
                );
            }
            last = *at;
        }
        follow.last = last;
        self.heard.extend(follow.feed(packets));
        if !packets.is_empty() {
            self.horizon = now + BATCH + HOLD;
        }
        Ok(())
    }
}
