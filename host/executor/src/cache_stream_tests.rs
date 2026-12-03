use super::*;
use exact_runner::response_body::PullMode;

#[test]
fn a_streamed_get_caches_only_complete_current_bytes_and_revalidates_them() {
    for mode in [CacheMode::Default, CacheMode::Reload] {
        for delayed_headers in [false, true] {
            read_overlapping_replies(mode, delayed_headers);
        }
    }
}

fn read_overlapping_replies(mode: CacheMode, delayed_headers: bool) {
    use exact_runner::response_body::BodyDelivery;
    let server = Server::new();
    let (core, woke) = server.core(false, true);
    let request = |ticket, mode| {
        let mut req = server.request("/menu");
        req.fetch = Some(ticket);
        req.cache = mode;
        job(ticket, req)
    };
    let receive = || {
        let (_, outcome, _) = collect(&core, &woke);
        let Outcome::FetchBody(BodyDelivery::Head(head, body)) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(head.status, 200);
        body
    };
    let open = |ticket, mode| {
        core.run(request(ticket, mode), None).unwrap();
        receive()
    };
    let read_chunk = |body: &exact_runner::response_body::ResponseBody| {
        let Outcome::FetchBody(BodyDelivery::Chunk(bytes)) = body.read(PullMode::Available) else {
            panic!("body read failed");
        };
        bytes
    };
    let miss = |ticket| {
        core.run(request(ticket, CacheMode::OnlyIfCached), None)
            .unwrap();
        assert!(matches!(
            collect(&core, &woke).1,
            Outcome::Failed {
                kind: FailureKind::Network,
                ..
            }
        ));
    };

    server.plan("/menu", Plan::new(200, FRESH, b"cancelled"));
    let cancelled = open(1, CacheMode::Default);
    assert_eq!(read_chunk(&cancelled), b"cancelled");
    cancelled.cancel();
    drop(cancelled);
    miss(2);

    let (release_old, held) = channel();
    let mut plan = Plan::new(200, FRESH, b"old");
    plan.held = delayed_headers.then_some(held);
    server.plan("/menu", plan);
    core.run(request(3, CacheMode::Default), None).unwrap();
    server.seen(2);
    let old = (!delayed_headers).then(receive);
    miss(4);
    server.plan(
        "/menu",
        Plan::new(
            200,
            &[("Cache-Control", "max-age=60"), ("ETag", "\"new\"")],
            b"new",
        ),
    );
    let fresh = open(5, mode);
    assert_eq!(read_chunk(&fresh), b"new");
    assert!(read_chunk(&fresh).is_empty());
    let old = old.unwrap_or_else(|| {
        release_old.send(()).unwrap();
        receive()
    });
    assert_eq!(read_chunk(&old), b"old");
    assert!(read_chunk(&old).is_empty());
    let (hit, cached) = ask(&core, &woke, request(6, CacheMode::OnlyIfCached));
    assert!(cached);
    assert_eq!(hit.body, b"new");

    server.plan("/menu", Plan::new(304, FRESH, b""));
    let (validated, cached) = ask(&core, &woke, request(7, CacheMode::NoCache));
    assert!(cached);
    assert_eq!(validated.status, 200);
    assert_eq!(validated.body, b"new");
    assert_eq!(first(&server.headers(3), "if-none-match"), Some("\"new\""));
    assert_eq!(server.count(), 4);
}

#[test]
fn a_write_invalidates_a_stream_that_reaches_eof_after_the_write() {
    use exact_runner::response_body::BodyDelivery;
    let server = Server::new();
    let (core, woke) = server.core(false, true);
    server.plan("/menu", Plan::new(200, FRESH, b"before"));
    let mut request = server.request("/menu");
    request.fetch = Some(1);
    core.run(job(1, request), None).unwrap();
    let Outcome::FetchBody(BodyDelivery::Head(_, body)) = collect(&core, &woke).1 else {
        panic!("expected a streaming GET");
    };
    server.plan("/menu", Plan::new(204, &[], b""));
    let mut write = server.request("/menu");
    write.method = "POST".into();
    assert_eq!(ask(&core, &woke, job(2, write)).0.status, 204);
    assert!(
        matches!(body.read(PullMode::Available), Outcome::FetchBody(BodyDelivery::Chunk(b)) if b == b"before")
    );
    assert!(
        matches!(body.read(PullMode::Available), Outcome::FetchBody(BodyDelivery::Chunk(b)) if b.is_empty())
    );
    let mut cached = server.request("/menu");
    cached.cache = CacheMode::OnlyIfCached;
    core.run(job(3, cached), None).unwrap();
    assert!(matches!(
        collect(&core, &woke).1,
        Outcome::Failed {
            kind: FailureKind::Network,
            ..
        }
    ));
    assert_eq!(server.count(), 2);
}

#[test]
fn a_full_cache_budget_still_delivers_streams_and_returns_space_after_cancel() {
    use exact_runner::response_body::BodyDelivery;
    let server = Server::new();
    let (core, woke) = server.core(false, true);
    let payload = vec![b'x'; 2 << 20];
    let mut readers = Vec::new();
    let mut ticket = 0;
    let mut download = |path: &str| {
        ticket += 1;
        server.plan(path, Plan::new(200, FRESH, &payload));
        let mut request = server.request(path);
        request.fetch = Some(ticket);
        core.run(job(ticket, request), None).unwrap();
        let Outcome::FetchBody(BodyDelivery::Head(_, reader)) = collect(&core, &woke).1 else {
            panic!("expected a streaming GET");
        };
        let mut offset = 0;
        while offset < payload.len() {
            let Outcome::FetchBody(BodyDelivery::Chunk(bytes)) = reader.read(PullMode::Collect)
            else {
                panic!("cache pressure interrupted a download");
            };
            assert!(!bytes.is_empty());
            assert_eq!(bytes, payload[offset..offset + bytes.len()]);
            offset += bytes.len();
        }
        reader
    };
    for i in 0..super::super::CAPACITY / payload.len() {
        readers.push(download(&format!("/held-{i}")));
    }
    let finish = |reader: exact_runner::response_body::ResponseBody| {
        assert!(
            matches!(reader.read(PullMode::Available), Outcome::FetchBody(BodyDelivery::Chunk(b)) if b.is_empty())
        );
    };
    finish(download("/extra"));
    let mut cached = server.request("/extra");
    cached.cache = CacheMode::OnlyIfCached;
    core.run(job(100, cached.clone()), None).unwrap();
    assert!(
        matches!(
            collect(&core, &woke).1,
            Outcome::Failed {
                kind: FailureKind::Network,
                ..
            }
        ),
        "partial readers exhausted the cache budget"
    );
    for reader in readers {
        reader.cancel();
    }
    finish(download("/extra"));
    let (hit, cached) = ask(&core, &woke, job(101, cached));
    assert!(cached);
    assert_eq!(hit.body, payload);
}
