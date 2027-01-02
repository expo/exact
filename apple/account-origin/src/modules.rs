//! Only a mounted login can start a provider, except one that answers for the device. Keep the
//! door's ticket through every sample so that a stream cannot follow a login change.
use crate::{AccountOrigin, Shows};
use exact_apple_session::app_modules::{decode_value, provider_reply, wire, Notice};
use exact_auth_door::{AccountDoor, AccountEngine, DoorCapability, Phase, Unheld};
use exact_engine_api::{Call, CallFailure, CallFailureKind, Engine, Reply, Ticket, Verdict};
use exact_secrets::LeasedBackend;
use exact_store_api::StoreDirectory;
use std::collections::{BTreeMap, BTreeSet};

struct Request {
    cap: DoorCapability,
    device: bool,
    /// A press made this call.
    gesture: bool,
    shape: exact_js_value::Shape,
    #[cfg(feature = "account-module-streams")]
    sequence: u64,
    /// Zero for a one-shot call. A latest-value stream needs only one slot.
    #[cfg(feature = "account-module-streams")]
    capacity: usize,
    start: Option<(String, Vec<u8>)>,
}

#[derive(Default)]
pub(crate) struct Providers {
    next: u64,
    live: BTreeMap<u64, Request>,
    /// Starts, pulls and cancellations, each with the window that asked.
    ready: Vec<(u64, u64)>,
    /// The door's generation at the last collection or press.
    generation: u64,
    /// Only the tickets issued by a press, until the door hands out its calls.
    pressed: BTreeSet<(u64, Ticket)>,
}

impl Providers {
    /// The tickets of two logins count alike, so nothing of the last one may stay.
    fn follow(&mut self, generation: u64) {
        if self.generation != generation {
            self.generation = generation;
            self.live.clear();
            self.ready.clear();
            self.pressed.clear();
        }
    }

    #[cfg(test)]
    pub(crate) fn no_pending_notices(&self) -> bool {
        self.ready.is_empty() && self.pressed.is_empty()
    }

    pub(crate) fn close(&mut self, window: u64) {
        self.live
            .retain(|_, request| request.cap.window() != window);
        self.ready.retain(|&(id, _)| id != window);
        self.pressed.retain(|&(id, _)| id != window);
    }

    pub(crate) fn collect<B: LeasedBackend + 'static, D: StoreDirectory + 'static, W: Shows>(
        &mut self,
        door: &mut AccountDoor<B, D, W>,
        calls: &mut Vec<Call<DoorCapability>>,
    ) {
        self.follow(door.generation());
        self.live.retain(|id, request| {
            let admitted = door.module_admitted(&request.cap);
            let change = (W::window(&W::asked(&request.cap)), *id);
            if !admitted && !self.ready.contains(&change) {
                self.ready.push(change);
            }
            admitted
        });
        calls.retain(|call| {
            let admitted = door.module_admitted(&call.capability);
            let plan = door.module_plan();
            let Some(row) = plan.module_named(&call.source) else {
                return true;
            };
            let package = plan.str(row.package);
            if !package.starts_with("local/") {
                return true;
            }
            let device = exact_auth_door::answers_for_device(package);
            if !admitted || !device && door.phase() != Phase::Inside {
                return false;
            }
            let (window, ticket) = (
                W::window(&W::asked(&call.capability)),
                AccountEngine::info(call.capability.engine()).ticket,
            );
            let gesture = self.pressed.contains(&(window, ticket))
                && (plan.mutations.iter()).any(|m| plan.str(m.name) == call.target);
            let (args, shape) = match wire(plan, row, &call.args) {
                Ok(pair) => pair,
                Err(why) => {
                    door.deliver(
                        &call.capability,
                        Reply::Called(Err(CallFailure::new(CallFailureKind::BadArguments, why))),
                    );
                    return false;
                }
            };
            self.next += 1;
            self.live.insert(
                self.next,
                Request {
                    cap: call.capability.clone(),
                    device,
                    gesture,
                    shape,
                    #[cfg(feature = "account-module-streams")]
                    sequence: 0,
                    #[cfg(feature = "account-module-streams")]
                    capacity: if row.live {
                        let schema: serde_json::Value =
                            serde_json::from_str(plan.str(row.substitute)).unwrap_or_default();
                        schema["stream"]["capacity"].as_u64().unwrap_or(1) as usize
                    } else {
                        0
                    },
                    start: Some((
                        format!("{}.{}", plan.str(row.package), plan.str(row.declared)),
                        args,
                    )),
                },
            );
            self.ready.push((window, self.next));
            false
        });
        // A busy door withholds the whole batch. Otherwise discard even cancelled tickets.
        if !door.contended() {
            self.pressed.clear();
        }
    }
}

pub(crate) enum Operation<'a> {
    Live,
    #[cfg(feature = "account-module-streams")]
    Sample(&'a [u8]),
    Reply(bool, &'a [u8]),
    #[cfg(not(exact_host_appkit))]
    Retire,
}

pub(crate) trait Modules {
    fn owns(&self, mount: u64, id: u64) -> bool;
    fn registration(&mut self) -> Result<String, Unheld>;
    /// What the window that shows `mount` starts and cancels. `activated` allows the calls that
    /// a press has just made there.
    fn take(&mut self, mount: u64, activated: &[Ticket]) -> Vec<Notice>;
    fn issuer(&mut self, id: u64) -> Option<&str>;
    fn perform(&mut self, id: u64, op: Operation) -> bool;
}

impl<B: LeasedBackend + 'static, D: StoreDirectory + 'static, W: Shows> Modules
    for AccountOrigin<B, D, W>
{
    fn owns(&self, mount: u64, id: u64) -> bool {
        self.providers
            .live
            .get(&id)
            .is_some_and(|request| W::window(&W::asked(&request.cap)) == self.window_of(mount))
    }

    fn registration(&mut self) -> Result<String, Unheld> {
        self.door.as_mut().ok_or(Unheld::Moved)?.call_registration()
    }

    fn take(&mut self, mount: u64, activated: &[Ticket]) -> Vec<Notice> {
        let window = self.window_of(mount);
        if !activated.is_empty() {
            let Some(door) = &self.door else {
                return Vec::new();
            };
            self.providers.follow(door.generation());
            self.providers
                .pressed
                .extend(activated.iter().map(|&ticket| (window, ticket)));
        }
        let Some(door) = &self.door else {
            return Vec::new();
        };
        let mut notices = Vec::new();
        self.providers.ready.retain(|&(asked, id)| {
            if asked != window {
                return true;
            }
            let Some(request) = self.providers.live.get(&id) else {
                notices.push(Notice::Cancel(id));
                return false;
            };
            if let Some((target, args)) = &request.start {
                if door.contended() {
                    return true;
                }
                #[cfg(feature = "account-module-streams")]
                let stream = request.capacity != 0;
                #[cfg(not(feature = "account-module-streams"))]
                let stream = false;
                notices.push(Notice::Start {
                    id,
                    stamp: AccountEngine::info(request.cap.engine()),
                    stream,
                    gesture: request.gesture,
                    origin: None,
                    target: target.clone(),
                    args: args.clone(),
                });
                #[cfg(feature = "account-module-streams")]
                if stream {
                    notices.push(Notice::Pull(id));
                }
                return false;
            }
            #[cfg(feature = "account-module-streams")]
            if request.sequence != 0 {
                // Swift waits after each sample. Keep the pull here until the door has room.
                if door.pending_module_samples(&request.cap) >= request.capacity {
                    return true;
                }
                notices.push(Notice::Pull(id));
            }
            false
        });
        notices
    }

    fn issuer(&mut self, id: u64) -> Option<&str> {
        let request = self.providers.live.get(&id)?;
        self.door.as_mut()?.module_issuer(&request.cap)
    }

    fn perform(&mut self, id: u64, op: Operation) -> bool {
        let Some(door) = self.door.as_mut() else {
            return false;
        };
        let Some(request) = self.providers.live.get_mut(&id) else {
            return false;
        };
        let verdict = match op {
            Operation::Live => {
                // A running stream checks only local admission here. Sample checks
                // the committed login under lease and queues the event if busy.
                #[cfg(feature = "account-module-streams")]
                if request.capacity != 0 && request.start.is_none() {
                    return door.module_admitted(&request.cap);
                }
                if !door.contended() && door.accepts_module(&request.cap, request.device) {
                    request.start = None;
                    return true;
                }
                let change = (W::window(&W::asked(&request.cap)), id);
                if door.contended()
                    && request.start.is_some()
                    && !self.providers.ready.contains(&change)
                {
                    self.providers.ready.push(change);
                }
                self.wake();
                return false;
            }
            #[cfg(feature = "account-module-streams")]
            Operation::Sample(body) => {
                if door.pending_module_samples(&request.cap) >= request.capacity {
                    return false;
                }
                let Some(value) = std::str::from_utf8(body)
                    .ok()
                    .and_then(|s| exact_js_value::from_json_text(s, &request.shape).ok())
                else {
                    return false;
                };
                let Some(sequence) = request.sequence.checked_add(1) else {
                    return false;
                };
                let verdict = door.module_sample(&request.cap, sequence, value);
                if matches!(verdict, Verdict::Accepted | Verdict::Queued) {
                    request.sequence = sequence;
                    let change = (W::window(&W::asked(&request.cap)), id);
                    if !self.providers.ready.contains(&change) {
                        self.providers.ready.push(change);
                    }
                }
                verdict
            }
            Operation::Reply(success, body) => {
                let request = self.providers.live.remove(&id).unwrap();
                let value = provider_reply(success, body).and_then(|b| {
                    decode_value(&request.shape, b)
                        .map_err(|(kind, why)| CallFailure::new(kind, why))
                });
                door.deliver(&request.cap, Reply::Called(value))
            }
            #[cfg(not(exact_host_appkit))]
            Operation::Retire => {
                let request = self.providers.live.remove(&id).unwrap();
                let failure =
                    CallFailure::new(CallFailureKind::Unavailable, "The presentation ended");
                door.deliver(&request.cap, Reply::Called(Err(failure)))
            }
        };
        self.wake();
        matches!(verdict, Verdict::Accepted | Verdict::Queued)
    }
}
