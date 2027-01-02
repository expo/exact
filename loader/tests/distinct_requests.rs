//! What a session of distinct addresses, like a search field's, leaves in the loader.
use exact_engine_api::*;
use exact_loader::{Exchange, Loader, Request, Transport};

#[allow(dead_code)]
#[path = "../../plan/tests/support/heap.rs"]
mod heap;

#[derive(Default)]
struct Asking(Vec<Work<CapabilityInfo>>);

impl Engine for Asking {
    type Capability = CapabilityInfo;
    fn info(capability: &CapabilityInfo) -> CapabilityInfo {
        capability.clone()
    }
    fn post(&mut self, _: Event) -> Verdict {
        Verdict::Queued
    }
    fn run(&mut self) -> Verdict {
        Verdict::Idle
    }
    fn sync(&mut self, _: Question) -> Result<Answered, Verdict> {
        Err(Verdict::Ended)
    }
    fn deliver(&mut self, _: &CapabilityInfo, _: Reply) -> Verdict {
        Verdict::Accepted
    }
    fn take_work(&mut self) -> Vec<Work<CapabilityInfo>> {
        core::mem::take(&mut self.0)
    }
    fn take_cancelled(&mut self) -> Vec<Ticket> {
        Vec::new()
    }
    fn resize(&mut self, _: Viewport) -> Verdict {
        Verdict::Accepted
    }
    fn acknowledge(&mut self, _: Acknowledgement) -> Verdict {
        Verdict::Accepted
    }
    fn refuse(&mut self, _: Acknowledgement) -> Verdict {
        Verdict::Accepted
    }
    fn take_revision(&mut self) -> Result<Option<Revision>, String> {
        Ok(None)
    }
    fn open(&mut self, _: &str) -> Result<String, Refusal> {
        unreachable!("no screen is opened")
    }
    fn url(&self) -> String {
        String::new()
    }
    fn turns(&self, _: u64) -> Vec<Turn> {
        Vec::new()
    }
}

struct Started(Option<Exchange>);

impl Transport for Started {
    fn start(&mut self, exchange: Exchange, _: &Request) {
        self.0 = Some(exchange);
    }
    fn abort(&mut self, _: &Exchange) {}
}

const CEILING: usize = 64 * 1024;

/// The bytes the loader holds after `requests` distinct ones, each answered with `cache_control`.
fn held(requests: u64, cache_control: &str) -> usize {
    let (_loader, stats) = heap::measure(|| {
        let mut loader = Loader::with_cache_ceiling(1024, CEILING);
        let (mut engine, mut wire) = (Asking::default(), Started(None));
        for ticket in 0..requests {
            engine.0.push(Work {
                capability: CapabilityInfo {
                    ticket,
                    session: 1,
                    generation: 1,
                    owner: 1,
                    kind: exact_model::Kind::OneShot,
                },
                target: "search".into(),
                method: "GET".into(),
                url: format!("https://api.example/search?q={ticket:06}"),
                headers: vec![("Accept".into(), "application/json".into())],
                body: Vec::new(),
                forced: false,
                cacheable: true,
            });
            loader.pump(&mut engine, &mut wire, ticket);
            let reply = Reply::Response {
                status: 200,
                headers: vec![("Cache-Control".into(), cache_control.into())],
                body: b"[]".to_vec(),
            };
            loader.complete(&wire.0.take().expect("a request"), reply, ticket);
            loader.pump(&mut engine, &mut wire, ticket);
        }
        loader
    });
    usize::try_from(stats.retained_bytes).unwrap()
}

#[test]
fn distinct_requests_hold_no_more_than_the_cache_ceiling() {
    assert_eq!(held(2_000, "no-store"), held(20, "no-store"));
    // The ceiling counts contents; the two trees and their spare room come on top.
    let kept = held(2_000, "max-age=600");
    assert!(
        (CEILING / 2..CEILING * 2).contains(&kept),
        "{kept} bytes held under a ceiling of {CEILING}"
    );
}
