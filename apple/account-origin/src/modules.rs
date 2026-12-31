//! Only a mounted login can start a provider. Keep the door's ticket through
//! every sample so that a stream cannot follow a login change.
use crate::{AccountOrigin, Shows};
use exact_apple_session::app_modules::{decode_value, provider_reply, wire, Notice};
use exact_auth_door::{AccountDoor, AccountEngine, DoorCapability, Phase};
use exact_engine_api::{Call, CallFailure, CallFailureKind, Engine, Reply, Verdict};
use exact_secrets::LeasedBackend;
use exact_store_api::StoreDirectory;
use std::collections::BTreeMap;

struct Request {
    cap: DoorCapability,
    shape: exact_js_value::Shape,
    sequence: u64,
}

#[derive(Default)]
pub(crate) struct Providers {
    next: u64,
    live: BTreeMap<u64, Request>,
    ready: Vec<Notice>,
}

impl Providers {
    pub(crate) fn collect<B: LeasedBackend + 'static, D: StoreDirectory + 'static, W: Shows>(
        &mut self,
        door: &mut AccountDoor<B, D, W>,
        calls: &mut Vec<Call<DoorCapability>>,
    ) {
        self.live.retain(|id, request| {
            if door.generation() != request.cap.generation() {
                return false;
            }
            if !door.module_admitted(&request.cap) {
                self.ready.push(Notice::Cancel(*id));
                return false;
            }
            true
        });
        self.ready.retain(|n| match n {
            Notice::Cancel(_) => true,
            Notice::Start { id, .. } => self.live.contains_key(id),
        });
        calls.retain(|call| {
            let admitted = door.module_admitted(&call.capability);
            let plan = door.module_plan();
            let Some(row) = plan.module_named(&call.source) else {
                return true;
            };
            if !plan.str(row.package).starts_with("local/") {
                return true;
            }
            if door.phase() != Phase::Inside || !admitted {
                return false;
            }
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
                    shape,
                    sequence: 0,
                },
            );
            self.ready.push(Notice::Start {
                id: self.next,
                stamp: AccountEngine::info(call.capability.engine()),
                stream: row.live,
                gesture: false,
                origin: None,
                target: format!("{}.{}", plan.str(row.package), plan.str(row.declared)),
                args,
            });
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
    fn registration(&self) -> Option<String>;
    fn take(&mut self) -> Vec<Notice>;
    fn issuer(&mut self, id: u64) -> Option<&str>;
    fn perform(&mut self, id: u64, op: Operation) -> bool;
}

impl<B: LeasedBackend + 'static, D: StoreDirectory + 'static, W: Shows> Modules
    for AccountOrigin<B, D, W>
{
    fn registration(&self) -> Option<String> {
        self.door.as_ref()?.call_registration()
    }

    fn take(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.providers.ready)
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
                if door.accepts_module(&request.cap) {
                    return true;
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
