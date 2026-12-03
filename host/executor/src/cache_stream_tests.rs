use super::*;
use exact_runner::response_body::{BodyDelivery, PullMode, ResponseBody};

fn get(server: &Server, path: &str, ticket: u64, mode: CacheMode) -> RequestOut {
    let mut req = server.request(path);
    req.fetch = Some(ticket);
    req.cache = mode;
    job(ticket, req)
}

fn reader(core: &Core, woke: &Receiver<()>) -> ResponseBody {
    let (_, outcome, _) = collect(core, woke);
    let Outcome::FetchBody(BodyDelivery::Head(head, body)) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(head.status, 200);
    body
}

fn chunk(body: &ResponseBody) -> Vec<u8> {
    let Outcome::FetchBody(BodyDelivery::Chunk(bytes)) = body.read(PullMode::Available) else {
        panic!("body read failed");
    };
    bytes
}

#[test]
fn a_streamed_get_caches_only_complete_current_bytes_and_revalidates_them() {
    for mode in [CacheMode::Default, CacheMode::Reload] {
        for delayed_headers in [false, true] {
            read_overlapping_replies(mode, delayed_headers);
        }
    }
}

fn read_overlapping_replies(mode: CacheMode, delayed_headers: bool) {
    let server = Server::new();
    let (core, woke) = server.core(false, true);
    let request = |ticket, mode| get(&server, "/menu", ticket, mode);
    let receive = || reader(&core, &woke);
    let open = |ticket, mode| {
        core.run(request(ticket, mode), None).unwrap();
        receive()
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
    assert_eq!(chunk(&cancelled), b"cancelled");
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
    assert_eq!(chunk(&fresh), b"new");
    assert!(chunk(&fresh).is_empty());
    let old = old.unwrap_or_else(|| {
        release_old.send(()).unwrap();
        receive()
    });
    assert_eq!(chunk(&old), b"old");
    assert!(chunk(&old).is_empty());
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

#[test]
fn a_late_304_answers_its_caller_without_restoring_the_old_representation() {
    for streamed in [true, false] {
        revalidate_after_replacement(streamed);
    }
}

fn revalidate_after_replacement(streamed: bool) {
    let server = Server::new();
    let (core, woke) = server.core(false, true);
    let request = |ticket, mode| get(&server, "/menu", ticket, mode);
    server.plan(
        "/menu",
        Plan::new(
            200,
            &[("Cache-Control", "max-age=0"), ("ETag", r#""old""#)],
            b"old",
        ),
    );
    core.run(request(1, CacheMode::Default), None).unwrap();
    let old = reader(&core, &woke);
    assert_eq!(chunk(&old), b"old");
    assert!(chunk(&old).is_empty());

    let (release, held) = channel();
    let mut validation = Plan::new(304, FRESH, b"");
    validation.held = Some(held);
    server.plan("/menu", validation);
    core.run(request(2, CacheMode::Default), None).unwrap();
    server.seen(2);
    assert_eq!(first(&server.headers(1), "if-none-match"), Some(r#""old""#));
    server.plan("/menu", Plan::new(200, FRESH, b"new"));
    if streamed {
        core.run(request(3, CacheMode::Default), None).unwrap();
        let newer = reader(&core, &woke);
        assert_eq!(chunk(&newer), b"new");
        assert!(chunk(&newer).is_empty());
    } else {
        assert_eq!(
            ask(&core, &woke, job(3, server.request("/menu"))).0.body,
            b"new"
        );
    }

    release.send(()).unwrap();
    let (ticket, outcome, _) = collect(&core, &woke);
    assert_eq!(ticket, 2);
    assert!(matches!(outcome, Outcome::Response(r) if r.status == 200 && r.body == b"old"));
    let (hit, cached) = ask(&core, &woke, request(4, CacheMode::OnlyIfCached));
    assert!(cached);
    assert_eq!(hit.body, b"new");
}

#[test]
fn a_late_reader_preserves_a_newer_buffered_fallback() {
    let server = Server::new();
    let (core, woke) = server.core(false, true);
    let mut readers = Vec::new();
    for index in 0..crate::STREAMS {
        let path = if index == 0 {
            "/menu".to_owned()
        } else {
            format!("/hold-{index}")
        };
        server.plan(&path, Plan::new(200, FRESH, b"old"));
        core.run(
            get(&server, &path, index as u64 + 1, CacheMode::Default),
            None,
        )
        .unwrap();
        readers.push(reader(&core, &woke));
    }
    let ticket = crate::STREAMS as u64 + 1;
    server.plan("/menu", Plan::new(200, FRESH, b"new"));
    let (new, _) = ask(
        &core,
        &woke,
        get(&server, "/menu", ticket, CacheMode::Default),
    );
    assert_eq!(new.body, b"new");
    assert_eq!(chunk(&readers[0]), b"old");
    assert!(chunk(&readers[0]).is_empty());
    let (hit, cached) = ask(
        &core,
        &woke,
        get(&server, "/menu", ticket + 1, CacheMode::OnlyIfCached),
    );
    assert!(cached);
    assert_eq!(hit.body, b"new");
}
