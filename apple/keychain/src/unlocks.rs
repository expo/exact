//! Each app worker shares its own protected names with the local authentication module
//! (LLP 1172.009.000 D4). Only the worker can consume an unlock.
//!
//! A name has two slots. The single unlock serves the next operation within 10 seconds. A hold,
//! which only a name whose grant declares `hold=` accepts, serves every read until its deadline,
//! and leaves the single unlock for a write or a removal.
use crate::{Protection, Unlock};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(10);

/// A reading of a clock that keeps counting while the device sleeps. `Instant` stops on Apple,
/// so a hold measured with it could outlast its time by however long the phone slept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Moment(Duration);

impl Moment {
    fn now() -> Self {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `clock_gettime` writes one `timespec` that the pointer owns.
        let status = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) };
        assert_eq!(status, 0, "CLOCK_MONOTONIC is always available");
        let seconds = u64::try_from(time.tv_sec).unwrap_or(0);
        let nanos = u32::try_from(time.tv_nsec).unwrap_or(0);
        Self(Duration::new(seconds, nanos))
    }

    fn after(self, length: Duration) -> Self {
        Self(self.0 + length)
    }
}

struct Entry {
    policy: Protection,
    /// How long one unlock may serve reads, when the grant declares `hold=`.
    hold: Option<Duration>,
    /// The single unlock and when it was given.
    waiting: Option<(Moment, Unlock)>,
    /// The hold and its deadline.
    held: Option<(Moment, Arc<Unlock>)>,
}

/// An unlock lent to one operation of the store.
pub(crate) struct Lent {
    pub(crate) unlock: Arc<Unlock>,
    /// Whether it is the name's hold, which a refused read must end.
    pub(crate) held: bool,
}

#[derive(Clone, Default)]
pub struct Unlocks(Arc<Mutex<BTreeMap<String, Entry>>>);

impl Unlocks {
    /// Make prompt policies available before the worker opens its store.
    pub fn from_grants(lines: &[String]) -> Result<Self, String> {
        let unlocks = Self::default();
        for line in lines {
            if let Some((name, presence)) = exact_grants::line_presence(line) {
                let hold = hold_of(&presence);
                unlocks.declare(name, Protection::from_presence(presence)?, hold);
            }
        }
        Ok(unlocks)
    }

    pub(crate) fn declare(&self, name: &str, policy: Protection, hold: Option<Duration>) {
        let mut names = self.0.lock().unwrap();
        if names
            .get(name)
            .is_none_or(|entry| entry.policy != policy || entry.hold != hold)
        {
            names.insert(
                name.to_owned(),
                Entry {
                    policy,
                    hold,
                    waiting: None,
                    held: None,
                },
            );
        }
    }

    pub(crate) fn policy(&self, name: &str) -> Option<Protection> {
        Some(self.0.lock().unwrap().get(name)?.policy)
    }

    /// Give the caller the displaced unlock to retire after releasing the carrier lock.
    /// For an unknown name, leave the incoming unlock with the caller. A hold stays.
    pub fn swap(&self, name: &str, unlock: &mut Option<Unlock>) -> Option<Protection> {
        let mut names = self.0.lock().unwrap();
        let entry = names.get_mut(name)?;
        let next = unlock.take().map(|u| (Moment::now(), u));
        *unlock = std::mem::replace(&mut entry.waiting, next).map(|(_, old)| old);
        Some(entry.policy)
    }

    /// Whether `name` accepts a hold, before a prompt opens for one.
    pub fn holds(&self, name: &str) -> Option<Protection> {
        let names = self.0.lock().unwrap();
        let entry = names.get(name)?;
        entry.hold.map(|_| entry.policy)
    }

    /// Install `unlock` as the hold of `name` for its declared length, or end the hold for
    /// `None`. Give the caller the displaced hold to retire after releasing the carrier lock;
    /// one still lent to a read ends when that read finishes. A name without `hold=` leaves
    /// the incoming unlock with the caller.
    pub fn hold(&self, name: &str, unlock: &mut Option<Unlock>) -> Option<Protection> {
        let mut names = self.0.lock().unwrap();
        let entry = names.get_mut(name)?;
        let length = entry.hold?;
        let next = unlock
            .take()
            .map(|u| (Moment::now().after(length), Arc::new(u)));
        let old = std::mem::replace(&mut entry.held, next);
        *unlock = old.and_then(|(_, old)| Arc::try_unwrap(old).ok());
        Some(entry.policy)
    }

    /// A worker can finish queued work after its view closes. Keep the policies in force.
    pub fn revoke_all(&self) {
        let mut ended: Vec<Unlock> = Vec::new();
        let mut lent: Vec<Arc<Unlock>> = Vec::new();
        for entry in self.0.lock().unwrap().values_mut() {
            if let Some((_, unlock)) = entry.waiting.take() {
                ended.push(unlock);
            }
            if let Some((_, unlock)) = entry.held.take() {
                lent.push(unlock);
            }
        }
        drop(ended);
        drop(lent);
    }

    /// The unlock for a read: the live hold, else the single unlock.
    pub(crate) fn for_read(&self, name: &str) -> Option<Lent> {
        let (expired_hold, waiting) = {
            let mut names = self.0.lock().unwrap();
            let entry = names.get_mut(name)?;
            match entry.held.take() {
                Some((deadline, unlock)) if Moment::now() < deadline => {
                    let lent = Arc::clone(&unlock);
                    entry.held = Some((deadline, unlock));
                    return Some(Lent {
                        unlock: lent,
                        held: true,
                    });
                }
                expired => (expired, entry.waiting.take()),
            }
        };
        drop(expired_hold);
        let unlock = live(waiting?)?;
        Some(Lent {
            unlock: Arc::new(unlock),
            held: false,
        })
    }

    /// The single unlock, for a write or a removal.
    pub(crate) fn take(&self, name: &str) -> Option<Unlock> {
        let waiting = self.0.lock().unwrap().get_mut(name)?.waiting.take()?;
        live(waiting)
    }

    /// A read can finish after another prompt has replaced its hold.
    pub(crate) fn end_hold(&self, name: &str, refused: &Arc<Unlock>) {
        let ended = self.0.lock().unwrap().get_mut(name).and_then(|entry| {
            entry
                .held
                .take_if(|(_, current)| Arc::ptr_eq(current, refused))
        });
        drop(ended);
    }
}

/// The single unlock while it is younger than [`LIMIT`]. An older one ends here, outside the lock.
fn live((given, unlock): (Moment, Unlock)) -> Option<Unlock> {
    (Moment::now() < given.after(LIMIT)).then_some(unlock)
}

/// The length of the hold that `presence` declares.
pub(crate) fn hold_of(presence: &exact_grants::Presence) -> Option<Duration> {
    presence
        .hold
        .map(|hold| Duration::from_secs(u64::from(hold.seconds)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn unlock() -> Unlock {
        // SAFETY: These tests never hand the placeholder to Security.
        unsafe { Unlock::new(std::ptr::null(), |_| {}) }
    }

    /// An unlock that counts its end in `ended`.
    fn counted(ended: &Arc<AtomicUsize>) -> Unlock {
        let ended = Arc::clone(ended);
        // SAFETY: These tests never hand the placeholder to Security.
        unsafe {
            Unlock::new(std::ptr::null(), move |_| {
                ended.fetch_add(1, Ordering::SeqCst);
            })
        }
    }

    fn policy() -> Protection {
        Protection::from_words("user-presence").unwrap().unwrap()
    }

    #[test]
    fn same_name_in_two_sessions() {
        let first = Unlocks::default();
        let second = Unlocks::default();
        let mut incoming = Some(unlock());
        assert!(first.swap("missing", &mut incoming).is_none());
        assert!(incoming.is_some());
        let policy = Protection::from_words("biometry-current-set")
            .unwrap()
            .unwrap();
        for slot in [&first, &second] {
            slot.declare("same", policy, None);
            assert_eq!(slot.swap("same", &mut Some(unlock())), Some(policy));
            // A separate call can bind the same grants while the unlock waits.
            slot.declare("same", policy, None);
        }
        second.revoke_all();
        assert_eq!(second.policy("same"), Some(policy));
        assert!(second.take("same").is_none());
        assert!(first.take("same").is_some());
        assert!(first.take("same").is_none());
    }

    #[test]
    fn another_prompt_or_the_deadline_retires_an_unused_unlock() {
        let slot = Unlocks::default();
        slot.declare("vault", policy(), None);
        slot.swap("vault", &mut Some(unlock()));
        let mut old = None;
        assert_eq!(slot.swap("vault", &mut old), Some(policy()));
        assert!(old.is_some());
        assert!(slot.take("vault").is_none());
        slot.swap("vault", &mut Some(unlock()));
        {
            let mut names = slot.0.lock().unwrap();
            let entry = names.get_mut("vault").unwrap();
            entry.waiting.as_mut().unwrap().0 .0 -= LIMIT;
        }
        assert!(slot.take("vault").is_none());
    }

    #[test]
    fn only_a_name_that_declares_a_hold_accepts_one() {
        let slot = Unlocks::default();
        slot.declare("vault", policy(), None);
        assert_eq!(slot.holds("vault"), None);
        assert_eq!(slot.holds("missing"), None);
        let mut incoming = Some(unlock());
        assert_eq!(slot.hold("vault", &mut incoming), None);
        assert!(
            incoming.is_some(),
            "the caller keeps an unlock it could not install"
        );
        slot.declare("vault", policy(), Some(Duration::from_secs(300)));
        assert_eq!(slot.holds("vault"), Some(policy()));
        assert_eq!(slot.hold("vault", &mut incoming), Some(policy()));
        assert!(incoming.is_none());
    }

    #[test]
    fn a_hold_serves_every_read_and_leaves_the_single_unlock_for_a_write() {
        let slot = Unlocks::default();
        slot.declare("totp", policy(), Some(Duration::from_secs(300)));
        slot.hold("totp", &mut Some(unlock()));
        for _ in 0..3 {
            assert!(slot.for_read("totp").unwrap().held);
        }
        assert!(slot.take("totp").is_none(), "a write needs its own prompt");
        slot.swap("totp", &mut Some(unlock()));
        assert!(
            slot.for_read("totp").unwrap().held,
            "reads keep using the hold"
        );
        assert!(
            slot.take("totp").is_some(),
            "the write takes the single unlock"
        );
        // A cancelled write prompt revokes the single unlock and nothing else.
        let mut revoked = None;
        slot.swap("totp", &mut revoked);
        assert!(slot.for_read("totp").unwrap().held);
    }

    #[test]
    fn a_hold_ends_at_its_deadline_on_refusal_on_replacement_and_with_the_worker() {
        let ended = Arc::new(AtomicUsize::new(0));
        let slot = Unlocks::default();
        slot.declare("totp", policy(), Some(Duration::from_secs(300)));

        slot.hold("totp", &mut Some(counted(&ended)));
        {
            let mut names = slot.0.lock().unwrap();
            let held = names.get_mut("totp").unwrap().held.as_mut().unwrap();
            held.0 .0 -= Duration::from_secs(300);
        }
        assert!(
            slot.for_read("totp").is_none(),
            "no read after the deadline"
        );
        assert_eq!(ended.load(Ordering::SeqCst), 1);

        slot.hold("totp", &mut Some(counted(&ended)));
        slot.end_hold("totp", &slot.for_read("totp").unwrap().unlock);
        assert!(slot.for_read("totp").is_none());
        assert_eq!(ended.load(Ordering::SeqCst), 2);

        slot.hold("totp", &mut Some(counted(&ended)));
        let lent = slot.for_read("totp").unwrap();
        let mut displaced = Some(counted(&ended));
        slot.hold("totp", &mut displaced);
        assert!(
            displaced.is_none(),
            "a hold lent to a read is not handed back"
        );
        assert_eq!(ended.load(Ordering::SeqCst), 2);
        slot.end_hold("totp", &lent.unlock);
        assert!(
            slot.for_read("totp").is_some(),
            "a late refusal leaves the replacement"
        );
        drop(lent);
        assert_eq!(
            ended.load(Ordering::SeqCst),
            3,
            "it ends when the read finishes"
        );

        let mut ending = None;
        slot.hold("totp", &mut ending);
        assert!(ending.is_some(), "the caller retires an ended hold");
        drop(ending);
        assert_eq!(ended.load(Ordering::SeqCst), 4);

        slot.hold("totp", &mut Some(counted(&ended)));
        slot.revoke_all();
        assert!(slot.for_read("totp").is_none());
        assert_eq!(ended.load(Ordering::SeqCst), 5);
    }

    #[test]
    fn changing_the_declared_hold_ends_the_current_one() {
        let slot = Unlocks::default();
        slot.declare("totp", policy(), Some(Duration::from_secs(300)));
        slot.hold("totp", &mut Some(unlock()));
        slot.declare("totp", policy(), Some(Duration::from_secs(300)));
        assert!(slot.for_read("totp").is_some());
        slot.declare("totp", policy(), Some(Duration::from_secs(60)));
        assert!(slot.for_read("totp").is_none());
    }

    #[test]
    fn the_clock_moves_forward() {
        let first = Moment::now();
        assert!(Moment::now() >= first);
        assert!(first.after(LIMIT) > first);
    }
}
