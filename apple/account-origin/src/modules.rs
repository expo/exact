//! Only a mounted login can start a provider, except one that answers for the device. Keep the
//! door's ticket through every sample so that a stream cannot follow a login change.
use crate::{AccountOrigin, Shows};
use exact_apple_session::app_modules::{decode_value, provider_reply, wire, Notice};
use exact_auth_door::{AccountDoor, AccountEngine, DoorCapability, Phase, Unheld};
use exact_engine_api::{Call, CallFailure, CallFailureKind, Engine, Reply, Ticket, Verdict};
use exact_secrets::LeasedBackend;
use exact_store_api::StoreDirectory;
use std::collections::BTreeMap;

/// Its answers belong to the device, so the page of a signed-out person has them too.
const DEVICE: &str = "local/@exact/login-item";

struct Request {
    cap: DoorCapability,
    device: bool,
    /// A press made this call.
    gesture: bool,
    shape: exact_js_value::Shape,
    sequence: u64,
    stream: bool,
    start: Option<(String, Vec<u8>)>,
}

#[derive(Default)]
pub(crate) struct Providers {
    next: u64,
    live: BTreeMap<u64, Request>,
    /// The requests to start or cancel, each with the window that asked.
    ready: Vec<(u64, u64)>,
    /// The door's generation at the last collection or press.
    generation: u64,
    /// For each window, the ticket after the last one that a press made.
    pressed: BTreeMap<u64, Ticket>,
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
            let device = package == DEVICE;
            if !admitted || !device && door.phase() != Phase::Inside {
                return false;
            }
            let (window, ticket) = (
                W::window(&W::asked(&call.capability)),
                AccountEngine::info(call.capability.engine()).ticket,
            );
            let gesture = (self.pressed.get(&window)).is_some_and(|end| ticket < *end)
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
                    sequence: 0,
                    stream: row.live,
                    start: Some((
                        format!("{}.{}", plan.str(row.package), plan.str(row.declared)),
                        args,
                    )),
                },
            );
            self.ready.push((window, self.next));
            false
        });
    }
}

pub(crate) enum Operation<'a> {
    Live,
    Sample(&'a [u8]),
    Reply(bool, &'a [u8]),
    Retire,
}

pub(crate) trait Modules {
    fn registration(&mut self) -> Result<String, Unheld>;
    /// What the window that shows `mount` starts and cancels. `activated` allows the calls that
    /// a press has just made there.
    fn take(&mut self, mount: u64, activated: bool) -> Vec<Notice>;
    fn issuer(&mut self, id: u64) -> Option<&str>;
    fn perform(&mut self, id: u64, op: Operation) -> bool;
}

impl<B: LeasedBackend + 'static, D: StoreDirectory + 'static, W: Shows> Modules
    for AccountOrigin<B, D, W>
{
    fn registration(&mut self) -> Result<String, Unheld> {
        self.door.as_mut().ok_or(Unheld::Moved)?.call_registration()
    }

    fn take(&mut self, mount: u64, activated: bool) -> Vec<Notice> {
        let window = self.window_of(mount);
        if activated {
            // The door takes these calls at its next pump, or once the store is free.
            let next = self
                .engine_for(mount)
                .map(|engine| engine.engine().next_ticket());
            if let (Ok(next), Some(door)) = (next, &self.door) {
                self.providers.follow(door.generation());
                self.providers.pressed.insert(window, next);
            }
        }
        if self.door.as_ref().is_some_and(|door| door.contended()) {
            return Vec::new();
        }
        let ready = std::mem::take(&mut self.providers.ready);
        let own: Vec<_>;
        (own, self.providers.ready) = ready.into_iter().partition(|(asked, _)| *asked == window);
        own.into_iter()
            .filter_map(|(_, id)| {
                let Some(request) = self.providers.live.get(&id) else {
                    return Some(Notice::Cancel(id));
                };
                let (target, args) = request.start.as_ref()?;
                Some(Notice::Start {
                    id,
                    stamp: AccountEngine::info(request.cap.engine()),
                    stream: request.stream,
                    gesture: request.gesture,
                    origin: None,
                    target: target.clone(),
                    args: args.clone(),
                })
            })
            .collect()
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
                if request.stream && request.start.is_none() {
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
            Operation::Sample(body) => {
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
                }
                verdict
            }
            Operation::Reply(..) | Operation::Retire => {
                let request = self.providers.live.remove(&id).unwrap();
                let value = match op {
                    Operation::Reply(success, body) => {
                        provider_reply(success, body).and_then(|b| {
                            decode_value(&request.shape, b)
                                .map_err(|(kind, why)| CallFailure::new(kind, why))
                        })
                    }
                    _ => Err(CallFailure::new(
                        CallFailureKind::Unavailable,
                        "The presentation ended",
                    )),
                };
                door.deliver(&request.cap, Reply::Called(value))
            }
        };
        self.wake();
        matches!(verdict, Verdict::Accepted | Verdict::Queued)
    }
}
