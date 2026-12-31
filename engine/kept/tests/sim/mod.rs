//! A person, a network, a server, a disk and a clock, all at random, drive the machine.
use exact_kept::*;
use std::collections::{BTreeMap, BTreeSet};

/// How long the server remembers an id, in ms.
const WITHIN: i64 = 400_000;
const OWNERS: [&str; 3] = ["a", "b", ""];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Server {
    Sound,
    IgnoresIds,
    ForgetsEarly,
    AcceptsOldIds,
    ForgetsRefusals,
    DoesNotClose,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fate {
    Working { until: i64, accepts: bool },
    Did,
    Refused,
}
struct Random(u64);
impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 33) % n
    }
    fn percent(&mut self, p: u64) -> bool {
        self.below(100) < p
    }
    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len() as u64) as usize]
    }
}
/// A request on its way. A copy has no one to answer.
struct Sent {
    at: i64,
    id: String,
    call: Call,
    answers: Option<u64>,
}
pub struct Sim {
    random: Random,
    machine: Machine,
    owner: String,
    /// Real time, and how wrong the device's clock is.
    real: i64,
    skew: i64,
    wake: Option<i64>,
    // The device
    disk: BTreeMap<String, String>,
    storing: Vec<(String, Option<Record>)>,
    /// The phase that storage said it has.
    saved: BTreeMap<String, Phase>,
    /// Every save fails; a removal does not.
    full: bool,
    calls: BTreeMap<String, (Call, u64)>,
    replies: Vec<(String, u64, End)>,
    turns: Vec<(String, Phase)>,
    serial: u64,
    // The world
    wire: Vec<Sent>,
    server: Server,
    fates: BTreeMap<String, (Fate, i64)>,
    works: BTreeMap<String, u32>,
    // What must hold
    owners: BTreeMap<String, String>,
    /// When each was sent, and until when it may be. A launch forgets the clock.
    times: BTreeMap<String, (i64, i64)>,
    /// Their time to send has passed, or the clock went back.
    passed: BTreeSet<String>,
    /// Their first save failed.
    unsaved: BTreeSet<String>,
    /// Since when each is closing.
    closing: BTreeMap<String, i64>,
    /// How many attempts a server may have.
    uncertain: BTreeMap<String, u32>,
    queue: bool,
    closes: bool,
    number: u64,
    heard: BTreeSet<String>,
    done: BTreeSet<String>,
    failed: BTreeSet<String>,
    /// The person cancelled these before a server could have them, after so many sends.
    cancelled: BTreeMap<String, u64>,
    /// The person stopped these after so many sends, when a server could have them.
    stopped: BTreeMap<String, u64>,
    /// The app forgot these in the turn that told them.
    forgotten: BTreeSet<String>,
    /// The person asked again since.
    over: BTreeSet<String>,
    pub seen: BTreeMap<String, u64>,
    /// Each step as JSON, for the web machine.
    pub trace: Option<Vec<String>>,
}
type Checked = Result<(), &'static str>;

/// An id carries its time, like a UUID of version 7.
fn stamp(id: &str) -> i64 {
    id.split_once('@').unwrap().1.parse().unwrap()
}
/// Each send has the next number.
fn numbered(id: &str) -> u64 {
    id[1..].split_once('@').unwrap().0.parse().unwrap()
}
/// `phase=Send` in a record.
const SENDS: &str = "\nphase=53656e64\n";
fn settled(phase: Phase) -> bool {
    matches!(phase, Phase::Done | Phase::Lost)
}

impl Sim {
    pub fn new(seed: u64, server: Server, traced: bool) -> Self {
        Self {
            random: Random(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1),
            machine: Machine::default(),
            owner: OWNERS[0].into(),
            real: 1_000_000,
            skew: 0,
            wake: None,
            disk: BTreeMap::new(),
            storing: Vec::new(),
            saved: BTreeMap::new(),
            full: false,
            calls: BTreeMap::new(),
            replies: Vec::new(),
            turns: Vec::new(),
            serial: 0,
            wire: Vec::new(),
            server,
            fates: BTreeMap::new(),
            works: BTreeMap::new(),
            owners: BTreeMap::new(),
            times: BTreeMap::new(),
            passed: BTreeSet::new(),
            unsaved: BTreeSet::new(),
            closing: BTreeMap::new(),
            uncertain: BTreeMap::new(),
            queue: false,
            closes: false,
            number: 0,
            heard: BTreeSet::new(),
            done: BTreeSet::new(),
            failed: BTreeSet::new(),
            cancelled: BTreeMap::new(),
            over: BTreeSet::new(),
            stopped: BTreeMap::new(),
            forgotten: BTreeSet::new(),
            seen: BTreeMap::new(),
            trace: traced.then(Vec::new),
        }
    }
    fn now(&self) -> i64 {
        self.real + self.skew
    }

    // The server

    fn advance(&mut self) {
        let (now, server) = (self.real, self.server);
        for (id, (fate, at)) in &mut self.fates {
            if let Fate::Working { until, accepts } = *fate {
                if now >= until {
                    *at = now;
                    *fate = Fate::Refused;
                    if accepts {
                        *fate = Fate::Did;
                        *self.works.entry(id.clone()).or_default() += 1;
                    }
                }
            }
        }
        let within = if server == Server::ForgetsEarly {
            WITHIN / 20
        } else {
            WITHIN
        };
        self.fates.retain(|id, (fate, at)| match fate {
            Fate::Working { .. } => true,
            Fate::Refused if server == Server::ForgetsRefusals => false,
            _ => now < stamp(id).max(*at) + within,
        });
    }
    fn result(&self, id: &str) -> End {
        match self.fates.get(id) {
            Some((Fate::Did, _)) => End::Answer(format!("order {id}")),
            Some((Fate::Refused, _)) => refused("denied"),
            _ => End::Lost,
        }
    }
    fn serve(&mut self, id: &str, call: Call) -> End {
        self.advance();
        let now = self.real;
        let checks = !matches!(self.server, Server::ForgetsEarly | Server::AcceptsOldIds);
        let old = checks && now >= stamp(id) + WITHIN;
        let known = self.fates.get(id).map(|(fate, _)| *fate);
        match (call, known) {
            (Call::Request, Some(_)) if self.server != Server::IgnoresIds => self.result(id),
            (Call::Request, _) if old => End::Lost,
            (Call::Request, _) => {
                let until = now + self.random.pick(&[0, 0, 300, 5_000]);
                let accepts = self.random.percent(70);
                self.fates
                    .insert(id.into(), (Fate::Working { until, accepts }, now));
                match (accepts, until > now) {
                    (_, true) => End::Lost,
                    (false, _) => refused("denied"),
                    (true, _) => {
                        self.advance();
                        self.result(id)
                    }
                }
            }
            (Call::Closing, Some(Fate::Refused)) => End::None,
            (Call::Closing, Some(_)) => self.result(id),
            (Call::Closing, None) if old => End::Lost,
            (Call::Closing, None) => {
                if self.server != Server::DoesNotClose {
                    self.fates.insert(id.into(), (Fate::Refused, now));
                }
                End::None
            }
        }
    }
    fn deliver(&mut self) {
        let real = self.real;
        let (due, later) = std::mem::take(&mut self.wire)
            .into_iter()
            .partition(|s| s.at <= real);
        self.wire = later;
        let due: Vec<Sent> = due;
        for sent in due {
            let end = self.serve(&sent.id, sent.call);
            if let Some(call) = sent.answers {
                let end = if self.random.percent(20) {
                    End::Lost
                } else {
                    end
                };
                self.replies.push((sent.id, call, end));
            }
        }
        self.advance();
    }

    // The device

    fn step(&mut self, input: Input) -> Checked {
        let now = self.now();
        for (id, (since, until)) in &self.times {
            if now < since - 60_000 || now >= *until {
                self.passed.insert(id.clone());
            }
        }
        match &input {
            Input::Time(_) => self.wake = None,
            Input::Send { record, .. } => {
                self.owners.insert(record.id.clone(), record.owner.clone());
                self.times
                    .insert(record.id.clone(), (record.since, record.send_until));
            }
            _ => {}
        }
        let random = self.random.below(1001) as f64 / 1000.0;
        let stays = !matches!(
            input,
            Input::Forget { .. } | Input::Owner { .. } | Input::Launch { .. }
        );
        let ends: Vec<Record> = self.machine.operations().map(|(r, _)| r.clone()).collect();
        let traced = self.trace.is_some().then(|| input_json(&input));
        let effects = self.machine.step(input, random);
        if let (Some(trace), Some(input)) = (&mut self.trace, traced) {
            let effects = list(effects.iter().map(effect_json));
            let read = |(r, s): (&Record, State)| format!("[{:?},\"{s:?}\"]", encode(r));
            let operations = list(self.machine.operations().map(read));
            trace.push(format!(r#"{{"input":{input},"random":{random},"effects":{effects},"operations":{operations}}}"#));
        }
        for old in ends.iter().filter(|r| stays && settled(r.phase)) {
            let shown = self.machine.operations().any(|(r, _)| r.id == old.id);
            if !shown && !self.disk.values().any(|t| after(old, t)) {
                return Err("an end vanished before a later operation was on disk");
            }
        }
        for effect in effects {
            let name = format!("{effect:?}");
            *self
                .seen
                .entry(name.split(['(', ' ']).next().unwrap().into())
                .or_default() += 1;
            self.effect(effect)?;
        }
        self.check()
    }
    fn effect(&mut self, effect: Effect) -> Checked {
        match effect {
            Effect::Save(r) => {
                if r.seen && !self.heard.contains(&format!("{} {:?}", r.id, r.phase)) {
                    return Err("saved as seen before the app's turn");
                }
                self.store(r.id.clone(), Some(r))?;
            }
            Effect::Remove(id) => {
                // An answer that comes late can still end a lost one.
                let ended = |phase: &&Phase| matches!(phase, Phase::Done | Phase::Failed);
                if self
                    .saved
                    .get(&id)
                    .filter(ended)
                    .is_some_and(|phase| !self.heard.contains(&format!("{id} {phase:?}")))
                {
                    return Err("removed an end before the app's turn");
                }
                self.store(id, None)?;
            }
            Effect::Start { id, call, request } => {
                if request != format!("{call:?} {id}") {
                    return Err("another request than the saved one");
                }
                self.start(id, call)?;
            }
            Effect::Cancel(id) => {
                self.calls
                    .remove(&id)
                    .ok_or("cancelled a call that does not run")?;
            }
            Effect::Tell { id, outcome } => {
                if self.owners.get(&id) != Some(&self.owner) {
                    return Err("told someone else");
                }
                let phase = match outcome {
                    Outcome::Done(_) => {
                        self.done.insert(id.clone());
                        if self.works.get(&id) != Some(&1) {
                            return Err("done, but the server did not do it once");
                        }
                        Phase::Done
                    }
                    Outcome::Failed(why) => {
                        if self.unsaved.contains(&id) && why.code != "storage" {
                            return Err("another reason than the failed save");
                        }
                        self.failed.insert(id.clone());
                        Phase::Failed
                    }
                    Outcome::Lost if self.calls.contains_key(&id) => {
                        return Err("lost, but the answer may still come");
                    }
                    Outcome::Lost => Phase::Lost,
                };
                self.turns.push((id, phase));
            }
            Effect::Wake(at) => self.wake = Some(at),
            Effect::Unreadable(_) => return Err("cannot read its own record"),
        }
        Ok(())
    }
    fn store(&mut self, id: String, record: Option<Record>) -> Checked {
        if self.storing.iter().any(|s| s.0 == id) {
            return Err("two changes of one record at once");
        }
        self.storing.push((id, record));
        Ok(())
    }
    fn start(&mut self, id: String, call: Call) -> Checked {
        let saved = self.disk.get(&id).ok_or("a call without a record")?;
        let saved = decode(saved).unwrap();
        if saved.owner != self.owner {
            return Err("a call for someone who is absent");
        }
        if self.calls.contains_key(&id) {
            return Err("two calls for one operation");
        }
        if call == Call::Request {
            let owner = Some(&saved.owner);
            let beside =
                |(id, c): (&String, &(Call, u64))| c.0 == call && self.owners.get(id) == owner;
            let before = |(r, _): (&Record, State)| r.place < saved.place && r.phase.open();
            if !saved.may_have || saved.phase != Phase::Send {
                return Err("a request without its mark on disk");
            } else if self.calls.iter().any(beside) {
                return Err("two requests at once");
            } else if self.machine.operations().any(before) {
                return Err("a request out of order");
            } else if self.passed.contains(&id) {
                return Err("a request after its time to send");
            } else if self.failed.contains(&id)
                || self.over.contains(&id)
                || self.stopped.get(&id) == Some(&0)
            {
                return Err("a request after its end");
            }
            let mine = self
                .cancelled
                .keys()
                .filter(|id| self.owners.get(*id) == owner);
            self.over.extend(mine.cloned());
            for (old, sends) in &mut self.stopped {
                if *sends < numbered(&id) && self.owners.get(old) == owner {
                    *sends = 0;
                }
            }
            *self.uncertain.entry(id.clone()).or_default() += 1;
        }
        self.serial += 1;
        self.calls.insert(id.clone(), (call, self.serial));
        match self.random.below(100) {
            0..=14 => self.replies.push((id, self.serial, End::Unsent)),
            // Before the server looks at the id.
            15..=19 => self.replies.push((id, self.serial, refused("401"))),
            chance => {
                let longest = if chance < 40 { 60_000 } else { 300 };
                let at = self.real + self.random.below(longest) as i64;
                if self.random.percent(15) {
                    let late = self
                        .random
                        .pick(&[20_000, 20_000, 20_000, 2 * WITHIN as u64]);
                    let at = at + self.random.below(late) as i64;
                    self.wire.push(Sent {
                        at,
                        id: id.clone(),
                        call,
                        answers: None,
                    });
                }
                self.wire.push(Sent {
                    at,
                    id,
                    call,
                    answers: Some(self.serial),
                });
            }
        }
        Ok(())
    }
    fn check(&mut self) -> Checked {
        for (r, state) in self.machine.operations() {
            *self.seen.entry(format!("{state:?}")).or_default() += 1;
            let asks = match r.phase {
                Phase::Send => state == State::Checking,
                phase => matches!(phase, Phase::Closing | Phase::Lost),
            };
            if asks && self.uncertain.get(&r.id).copied().unwrap_or(0) == 0 {
                return Err("asks about a request that no server can have");
            }
            let away = self.fates.contains_key(&r.id) || self.wire.iter().any(|s| s.id == r.id);
            if state == State::Waiting && away {
                return Err("waits, but a server may have it");
            }
            let sends = r.phase == Phase::Send;
            if state == State::Waiting && sends && !self.disk.contains_key(&r.id) {
                return Err("waits, but a launch would not know it");
            }
            if state == State::Closing {
                self.closing.entry(r.id.clone()).or_insert(self.real);
            }
        }
        for id in self
            .calls
            .keys()
            .filter(|id| self.owners.get(*id) == Some(&self.owner))
        {
            if !self.machine.operations().any(|(r, _)| r.id == *id) {
                return Err("a call for an operation that is gone");
            }
        }
        if self.failed.iter().any(|id| self.works.contains_key(id)) {
            return Err("failed, but the server did it");
        }
        if self.over.iter().any(|id| self.works.contains_key(id)) {
            return Err("cancelled, but the server did it");
        }
        if self.works.values().any(|times| *times > 1) {
            return Err("the server did it twice");
        }
        Ok(())
    }

    // What can happen

    fn launch(&mut self) -> Checked {
        self.calls.clear();
        self.replies.clear();
        self.turns.clear();
        self.wake = None;
        self.uncertain.clear();
        self.passed.clear();
        self.forgotten.clear();
        self.closing.clear();
        self.unsaved.clear();
        self.saved.clear();
        for (id, text) in &self.disk {
            let r = decode(text).unwrap();
            self.saved.insert(id.clone(), r.phase);
            if r.may_have {
                self.uncertain.insert(id.clone(), 1);
            }
        }
        let records = self.disk.clone().into_iter().collect();
        self.step(Input::Launch {
            records,
            owner: self.owner.clone(),
            now: self.now(),
        })
    }
    fn crash(&mut self) -> Checked {
        for (id, record) in std::mem::take(&mut self.storing) {
            if self.random.percent(50) && !(self.full && record.is_some()) {
                self.write(id, record);
            }
        }
        // A launch may find what was cancelled just before, but not with one sent since.
        let (disk, over) = (&self.disk, &self.over);
        let sends = |id: &String| disk.get(id).is_some_and(|t| t.contains(SENDS));
        let since = self.cancelled.iter().filter(|(id, _)| sends(id));
        for (old, number) in since {
            let later = |id: &&String| {
                numbered(id) > *number && self.owners[*id] == self.owners[old] && sends(id)
            };
            if disk.keys().any(|id| later(&id)) {
                return Err("a cancelled operation beside its successor");
            }
        }
        self.cancelled
            .retain(|id, _| !disk.contains_key(id) || over.contains(id));
        self.launch()
    }
    fn write(&mut self, id: String, record: Option<Record>) {
        match record {
            Some(r) => self.disk.insert(id, encode(&r)),
            None => self.disk.remove(&id),
        };
    }
    fn stored(&mut self, at: usize, fails: u64) -> Checked {
        let (id, record) = self.storing.remove(at);
        let succeeded = !(self.random.percent(fails) || self.full && record.is_some());
        if succeeded {
            self.saved.remove(&id);
            if let Some(r) = &record {
                self.saved.insert(id.clone(), r.phase);
            }
        } else if !self.saved.contains_key(&id)
            && record.as_ref().is_some_and(|r| r.phase == Phase::Send)
        {
            self.unsaved.insert(id.clone());
        }
        // A rename can last although the sync after it failed.
        if succeeded || !(self.full && record.is_some()) && self.random.percent(50) {
            self.write(id.clone(), record);
        }
        self.step(Input::Stored {
            id,
            succeeded,
            now: self.now(),
        })
    }
    fn ended(&mut self, at: usize) -> Checked {
        let (id, serial, end) = self.replies.remove(at);
        let Some((call, _)) = self.calls.get(&id).copied().filter(|c| c.1 == serial) else {
            return Ok(());
        };
        self.calls.remove(&id);
        if call == Call::Request && end == End::Unsent {
            *self.uncertain.get_mut(&id).unwrap() -= 1;
        }
        self.step(Input::Ended {
            id,
            end,
            now: self.now(),
        })
    }
    fn told(&mut self) -> Checked {
        let (id, phase) = self.turns.remove(0);
        // What the app does in its turn comes first.
        let choice = self.random.below(8);
        match choice {
            0 => self.forget()?,
            1 if self.turns.is_empty() => self.send()?,
            _ => {}
        }
        self.heard.insert(format!("{id} {phase:?}"));
        if choice == 0 {
            self.forgotten.insert(id.clone());
        }
        self.step(Input::Told {
            id,
            now: self.now(),
        })
    }
    fn send(&mut self) -> Checked {
        self.number += 1;
        let (now, number) = (self.now(), self.number);
        // The order of the ids is not the order of the sends.
        let first = char::from(b'z' - (number % 20) as u8);
        let id = format!("{first}{number}@{now}");
        let until = now + self.random.pick(&[501, 5_001, 60_001]);
        let request = format!("Request {id}");
        let mut record = Record::new(
            id.clone(),
            "buy".into(),
            self.owner.clone(),
            now,
            until,
            request,
        );
        if self.closes {
            record.closing = Some(format!("Closing {id}"));
            record.close_until = now + WITHIN;
        }
        self.step(Input::Send {
            record,
            queue: self.queue,
            now,
        })
    }
    /// Without `queue`, a tap does nothing while the app shows an open operation.
    fn tap(&mut self) -> Checked {
        let count = |m: &Machine| m.operations().count();
        let open = self
            .machine
            .operations()
            .any(|(_, s)| !matches!(s, State::Done | State::Failed | State::Lost));
        let before = count(&self.machine);
        self.send()?;
        if open && !self.queue && count(&self.machine) > before {
            return Err("a second operation beside an open one");
        }
        Ok(())
    }
    fn forget(&mut self) -> Checked {
        let states = |m: &Machine| -> Vec<(String, State)> {
            m.operations().map(|(r, s)| (r.id.clone(), s)).collect()
        };
        let before = states(&self.machine);
        let closing = self.closing.clone();
        self.step(Input::Forget {
            mutation: "buy".into(),
            now: self.now(),
        })?;
        let after = states(&self.machine);
        for (id, state) in before {
            let unsent = matches!(state, State::Waiting | State::Sending);
            let sends = unsent || state == State::Checking;
            if sends && after.iter().any(|(other, _)| *other == id) {
                self.stopped.insert(id.clone(), self.number);
            }
            if unsent && !after.iter().any(|(other, _)| *other == id) {
                self.cancelled.insert(id, self.number);
            } else if state == State::Closing
                && !after.iter().any(|(other, _)| *other == id)
                && self.real < closing[&id] + 10_000
            {
                return Err("a second tap abandoned a request");
            }
        }
        Ok(())
    }
    fn switch(&mut self, owner: &str) -> Checked {
        self.owner = owner.into();
        let owners = &self.owners;
        self.turns.retain(|(id, _)| owners[id] == owner);
        self.step(Input::Owner {
            owner: owner.into(),
            now: self.now(),
        })
    }
    fn jump(&mut self, skew: i64) -> Checked {
        self.skew = skew;
        self.closing.values_mut().for_each(|since| *since = 0);
        self.step(Input::Time(self.now()))
    }
    pub fn run(&mut self, steps: u64) -> Checked {
        self.queue = self.random.percent(40);
        self.closes = self.random.percent(75);
        let jumps = self.random.percent(30);
        let fails = if self.random.percent(50) {
            0
        } else {
            self.random.below(60)
        };
        let fills = self.random.percent(12);
        self.launch()?;
        for step in 0..steps {
            self.full = fills && step > steps / 2;
            self.deliver();
            match self.random.below(80) {
                // The app takes no tap while an end waits for its turn.
                0..=7 if self.queue || self.turns.is_empty() => self.tap()?,
                8..=31 if !self.storing.is_empty() => {
                    let at = self.random.below(self.storing.len() as u64) as usize;
                    self.stored(at, fails)?;
                }
                32..=43 if !self.replies.is_empty() => {
                    let at = self.random.below(self.replies.len() as u64) as usize;
                    self.ended(at)?;
                }
                44..=55 if !self.turns.is_empty() => self.told()?,
                56 => self.crash()?,
                57 => self.forget()?,
                58 => {
                    let owner = self.random.pick(&OWNERS);
                    self.switch(owner)?;
                }
                59 if jumps => {
                    let skews = [0, 0, -50_000, -200_000, 100_000, 1_000_000];
                    let skew = self.random.pick(&skews);
                    if self.queue {
                        self.send()?;
                    }
                    self.jump(skew)?;
                    if self.queue {
                        self.send()?;
                    }
                }
                _ => {
                    let longest = if self.random.percent(60) { 700 } else { 40_000 };
                    self.real += self.random.below(longest) as i64;
                    if self.wake.is_some_and(|at| at <= self.now()) {
                        self.step(Input::Time(self.now()))?;
                    }
                }
            }
        }
        self.settle()
    }
    /// The world calms down, and only the wake that was asked for moves the time.
    fn settle(&mut self) -> Checked {
        self.jump(0)?;
        for owner in OWNERS {
            self.switch(owner)?;
            for _ in 0..3000 {
                self.deliver();
                if !self.storing.is_empty() {
                    self.stored(0, 0)?;
                } else if !self.replies.is_empty() {
                    self.ended(0)?;
                } else if !self.turns.is_empty() {
                    self.told()?;
                } else if let Some(at) = self.wire.iter().map(|s| s.at).min() {
                    self.real = self.real.max(at);
                } else if let Some(at) = self.wake {
                    let waits = |(r, _): (&Record, State)| {
                        r.phase.open() || self.disk.get(&r.id) != Some(&encode(r))
                    };
                    if at > self.now() + 30_000 && self.machine.operations().any(waits) {
                        return Err("sleeps for more than 30 s");
                    }
                    self.real = self.real.max(at);
                    self.step(Input::Time(self.now()))?;
                } else {
                    break;
                }
            }
            if self
                .machine
                .operations()
                .any(|(r, _)| !settled(r.phase) || !r.seen)
            {
                return Err("an operation that nobody settles");
            }
        }
        let open = |text: &String| {
            let r = decode(text).unwrap();
            r.phase.open() || !r.seen
        };
        if !self.full && self.disk.values().any(open) {
            return Err("an open record that nobody settles");
        }
        if self.forgotten.iter().any(|id| self.disk.contains_key(id)) {
            return Err("a launch would show what the app forgot");
        }
        Ok(())
    }
}
fn refused(code: &str) -> End {
    End::Refused(Failure {
        code: code.into(),
        message: "no".into(),
        reason: String::new(),
    })
}
/// `text` is a later operation of the same person than `old`.
fn after(old: &Record, text: &str) -> bool {
    let r = decode(text).unwrap();
    r.owner == old.owner && r.place > old.place
}

// The strings here are ASCII, for which the debug form is also JSON.

fn list(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(","))
}
fn failure_json(f: &Failure) -> String {
    format!(
        r#"{{"code":{:?},"message":{:?},"reason":{:?}}}"#,
        f.code, f.message, f.reason
    )
}
fn input_json(input: &Input) -> String {
    match input {
        Input::Launch {
            records,
            owner,
            now,
        } => {
            let records = list(
                records
                    .iter()
                    .map(|(key, text)| format!("[{key:?},{text:?}]")),
            );
            format!(r#"{{"type":"Launch","records":{records},"owner":{owner:?},"now":{now}}}"#)
        }
        Input::Send {
            record: r,
            queue,
            now,
        } => {
            let closing = r
                .closing
                .as_ref()
                .map_or("null".into(), |c| format!("{c:?}"));
            format!(
                r#"{{"type":"Send","queue":{queue},"now":{now},"record":{{"id":{:?},"mutation":{:?},"owner":{:?},"place":0,"since":{},"send_until":{},"close_until":{},"request":{:?},"closing":{closing},"phase":"Send","may_have":false,"attempts":0,"refusal":null,"answer":null,"seen":false}}}}"#,
                r.id, r.mutation, r.owner, r.since, r.send_until, r.close_until, r.request
            )
        }
        Input::Stored { id, succeeded, now } => {
            format!(r#"{{"type":"Stored","id":{id:?},"succeeded":{succeeded},"now":{now}}}"#)
        }
        Input::Ended { id, end, now } => {
            let end = match end {
                End::Answer(answer) => format!(r#"{{"type":"Answer","answer":{answer:?}}}"#),
                End::Refused(f) => format!(r#"{{"type":"Refused","failure":{}}}"#, failure_json(f)),
                end => format!(r#"{{"type":"{end:?}"}}"#),
            };
            format!(r#"{{"type":"Ended","id":{id:?},"end":{end},"now":{now}}}"#)
        }
        Input::Time(now) => format!(r#"{{"type":"Time","now":{now}}}"#),
        Input::Forget { mutation, now } => {
            format!(r#"{{"type":"Forget","mutation":{mutation:?},"now":{now}}}"#)
        }
        Input::Owner { owner, now } => {
            format!(r#"{{"type":"Owner","owner":{owner:?},"now":{now}}}"#)
        }
        Input::Told { id, now } => {
            format!(r#"{{"type":"Told","id":{id:?},"now":{now}}}"#)
        }
    }
}
fn effect_json(effect: &Effect) -> String {
    match effect {
        Effect::Save(r) => format!(r#"{{"type":"Save","record":{:?}}}"#, encode(r)),
        Effect::Remove(id) => format!(r#"{{"type":"Remove","id":{id:?}}}"#),
        Effect::Start { id, call, request } => {
            format!(r#"{{"type":"Start","id":{id:?},"call":"{call:?}","request":{request:?}}}"#)
        }
        Effect::Cancel(id) => format!(r#"{{"type":"Cancel","id":{id:?}}}"#),
        Effect::Tell { id, outcome } => {
            let outcome = match outcome {
                Outcome::Done(answer) => format!(r#"{{"type":"Done","answer":{answer:?}}}"#),
                Outcome::Failed(f) => {
                    format!(r#"{{"type":"Failed","failure":{}}}"#, failure_json(f))
                }
                Outcome::Lost => r#"{"type":"Lost"}"#.into(),
            };
            format!(r#"{{"type":"Tell","id":{id:?},"outcome":{outcome}}}"#)
        }
        Effect::Wake(at) => format!(r#"{{"type":"Wake","at":{at}}}"#),
        Effect::Unreadable(key) => format!(r#"{{"type":"Unreadable","key":{key:?}}}"#),
    }
}
