//! An actor owns its outstanding exchanges. Only owned bytes leave its worker.
use super::{ActorInstance, IbexActorRuntime};
use crate::capsec::{http_headroom, http_options, http_response_js, js_str, wrap_frozen_binding};
use crate::capsec_carriers::{CarrierError, ExactHttpCarrier, HttpResponse, HttpTransport};
use crate::download::{self, Written};
use crate::upload::{self, Progress, RequestBody};
use crate::{CapSecResolver, IbexAppCarrier, IbexEngine};
use ibex_bc::CapManifest;
use ibex_value::Value;
use ibex_vm::modules_rt::CapabilityResolver;
use ibex_vm::promise::{alloc_promise, settle_promise, PROMISE_FULFILLED, PROMISE_REJECTED};
use ibex_vm::Vm;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

/// The requests that one actor can have out.
const LIMIT: usize = 8;

/// The heap that the objects around a body need, and a little for the code that reads it.
const AROUND_A_BODY: usize = 16 * 1024;

type ResultBytes = Result<(HttpResponse, Option<Written>), CarrierError>;
type SendRequest = Box<dyn FnOnce(Arc<dyn HttpTransport>) -> ResultBytes + Send>;

/// The numbers name the promise that the reply settles.
pub struct FetchReply(ActorInstance, usize, ResultBytes);
pub struct Fetch(ActorInstance, usize, SendRequest);

impl Fetch {
    pub fn send(self, transport: Arc<dyn HttpTransport>) -> FetchReply {
        FetchReply(self.0, self.1, (self.2)(transport))
    }
}

#[derive(Default)]
pub(super) struct Exchanges {
    /// The first of `LIMIT` roots, which hold the promises.
    roots: Option<usize>,
    /// What each request that is out uploads, by the number of its promise.
    out: BTreeMap<usize, Option<Arc<Progress>>>,
    requests: VecDeque<(usize, SendRequest)>,
}

impl Exchanges {
    pub(super) fn open(&mut self, vm: &mut Vm) {
        self.roots = Some(vm.push_root(Value::UNDEFINED));
        for _ in 1..LIMIT {
            vm.push_root(Value::UNDEFINED);
        }
    }

    pub(super) fn pending(&self) -> bool {
        !self.out.is_empty()
    }

    fn settle(&mut self, vm: &mut Vm, number: usize, reply: ResultBytes) {
        let root = self.roots.unwrap() + number;
        self.out.remove(&number);
        let reply = reply.and_then(|(response, written)| Ok((fitting(vm, response)?, written)));
        let result = match reply {
            Ok((response, written)) => http_response_js(vm, response, written),
            Err(error) => Err(error.into_js_error(vm)),
        };
        let (state, value) = match result {
            Ok(value) => (PROMISE_FULFILLED, value),
            Err(error) => (PROMISE_REJECTED, error),
        };
        let promise = vm.root_at(root).as_ptr().unwrap();
        let _ = settle_promise(vm, promise, state, value);
        vm.roots.handles[root] = Value::UNDEFINED;
    }
}

/// Several replies can each fit the memory that was free when their requests left, but not all
/// of them. Refuse one that no longer fits, because running out of memory ends the actor.
fn fitting(vm: &mut Vm, response: HttpResponse) -> Result<HttpResponse, CarrierError> {
    // A character can take two bytes, and a cookie is kept twice.
    let header = |(name, value): &(String, String)| 64 + name.len() + 4 * value.len();
    let headers: usize = response.headers.iter().map(header).sum();
    let size = AROUND_A_BODY + headers + response.body.len();
    if size > http_headroom(vm) {
        let _ = vm.collect_major();
    }
    if size > http_headroom(vm) {
        let why = "response exceeds VM heap headroom".into();
        return Err(CarrierError::HeapBudgetExceeded(why));
    }
    Ok(response)
}

#[derive(Clone)]
struct Resolver {
    policy: CapSecResolver,
    session: crate::CapSecSession,
    replies: Result<download::Read, &'static str>,
    exchanges: Arc<Mutex<Exchanges>>,
}

impl CapabilityResolver for Resolver {
    fn allows(&self, package: &str, cap: &str) -> bool {
        self.policy.allows(package, cap)
    }

    fn verify_module_load(
        &self,
        bytes: &[u8],
        manifest: Option<&CapManifest>,
    ) -> Result<(), String> {
        self.policy.verify_module_load(bytes, manifest)
    }

    fn resolve(&mut self, vm: &mut Vm, package: &str, cap: &str) -> Result<Value, Value> {
        if cap != "exact:http" || !self.allows(package, cap) {
            return self.policy.resolve(vm, package, cap);
        }
        let package = package.to_owned();
        let session = self.session.clone();
        let replies = self.replies;
        let exchanges = self.exchanges.clone();
        let (fetch, _) = vm
            .mint_host_cap(
                "exact:http.fetch",
                Box::new(move |vm, _, args| {
                    let Some(url) = args
                        .first()
                        .and_then(|v| js_str(vm, *v))
                        .map(|s| s.into_owned())
                    else {
                        return Err(vm.make_type_error("fetch requires a URL"));
                    };
                    let Some(options) = args.get(1).filter(|v| v.is_object()) else {
                        return Err(vm.make_type_error(
                            "Use await fetch(url, {method, headers, body}) in dataActor",
                        ));
                    };
                    // Getters may themselves call fetch. Read all fields before claiming a number.
                    let (method, headers, body, to) =
                        http_options(vm, *options, Ok(upload::read), replies)?;
                    let mut exchanges = exchanges.lock().unwrap();
                    let Some(roots) = exchanges.roots else {
                        return Err(vm.make_type_error("Call fetch inside the actor source"));
                    };
                    let free = |number: &usize| !exchanges.out.contains_key(number);
                    let Some(number) = (0..LIMIT).find(free) else {
                        return Err(vm.make_type_error(&format!(
                            "dataActor has {LIMIT} requests out. Await one before starting another"
                        )));
                    };
                    let promise =
                        alloc_promise(vm).map_err(|_| vm.make_range_error("out of memory"))?;
                    let promise = Value::from_object(promise);
                    vm.roots.handles[roots + number] = promise;
                    let upload = match &body {
                        RequestBody::File(upload) => Some(upload.progress.clone()),
                        RequestBody::Bytes(_) => None,
                    };
                    let limit = http_headroom(vm);
                    let session = session.clone();
                    let package = package.clone();
                    exchanges.out.insert(number, upload);
                    let send: SendRequest = Box::new(move |transport| {
                        ExactHttpCarrier::new(session, transport)
                            .fetch_to(&package, &url, &method, headers, body, limit, to)
                    });
                    exchanges.requests.push_back((number, send));
                    Ok(promise)
                }),
            )
            .map_err(|_| vm.make_range_error("capability table exhausted"))?;
        let fetch = vm.push_root(fetch);
        let exchanges = self.exchanges.clone();
        let progress = vm.mint_host_cap(
            "exact:http.uploadProgress",
            Box::new(move |vm, _, _| {
                let sum = |a: (u64, u64), b: (u64, u64)| (a.0 + b.0, a.1 + b.1);
                let sent = (exchanges.lock().unwrap().out.values().flatten())
                    .filter_map(|upload| upload.read())
                    .reduce(sum);
                let Some((loaded, total)) = sent else {
                    return Ok(Value::UNDEFINED);
                };
                let number = |n: u64| Value::from_f64(n as f64);
                wrap_frozen_binding(vm, &[("loaded", number(loaded)), ("total", number(total))])
            }),
        );
        let live = vm.root_at(fetch);
        vm.pop_roots(fetch);
        let (progress, _) =
            progress.map_err(|_| vm.make_range_error("capability table exhausted"))?;
        wrap_frozen_binding(vm, &[("fetch", live), ("uploadProgress", progress)])
    }
}

pub(super) type Install = fn(&mut IbexEngine, &IbexAppCarrier) -> Option<Arc<Mutex<Exchanges>>>;

impl IbexActorRuntime {
    /// Enable only on a worker that dispatches and cancels actor requests.
    pub fn enable_http(&mut self) {
        self.install_http = Some(|engine, app| {
            let http = app.install_http.as_ref()?;
            let session = http.session.clone();
            engine.allow_fetch_profile();
            let exchanges = Arc::default();
            engine.install_resolver(Resolver {
                policy: CapSecResolver::new(session.clone()),
                session,
                replies: http.replies,
                exchanges: Arc::clone(&exchanges),
            });
            Some(exchanges)
        });
    }

    /// The oldest request that the host has not sent yet.
    pub fn take_fetch(&self) -> Option<Fetch> {
        let http = self.realm.as_ref()?.http.as_ref()?;
        let (number, send) = http.lock().unwrap().requests.pop_front()?;
        Some(Fetch(self.instance(), number, send))
    }

    pub fn complete_fetch(&mut self, reply: FetchReply) {
        let FetchReply(instance, number, reply) = reply;
        if instance == self.instance {
            self.run_local(super::Input::Fetched(Box::new(move |vm, exchanges| {
                exchanges.settle(vm, number, reply)
            })));
        }
    }
}
