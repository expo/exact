mod sim;
use exact_kept::*;
use sim::{Server, Sim};
use std::{fs, path::Path, process::Command};

/// A record with a value in every field, some of them not ASCII.
fn full() -> Record {
    Record {
        id: "id".into(),
        mutation: "buy".into(),
        owner: "é".into(),
        place: 7,
        since: 0,
        send_until: 1000,
        close_until: 9_007_199_254_740_991,
        request: "\u{feff}text\n😀".into(),
        closing: Some(String::new()),
        phase: Phase::Done,
        may_have: true,
        attempts: u32::MAX,
        refusal: Some(Failure {
            code: "denied".into(),
            message: "no".into(),
            reason: "policy".into(),
        }),
        answer: Some("answer".into()),
        seen: true,
    }
}
fn framed(body: &str) -> String {
    let mix = |h: u32, b: u8| (h ^ u32::from(b)).wrapping_mul(16777619);
    format!("kept:1:{:08x}\n{body}", body.bytes().fold(2166136261, mix))
}
/// Texts that are records, and texts that are not.
fn texts() -> (Vec<String>, Vec<String>) {
    let text = encode(&full());
    let body = text.split_once('\n').unwrap().1;
    let mut damaged: Vec<String> = (0..text.len())
        .map(|i| {
            let mut bytes = text.clone().into_bytes();
            bytes[i] = if bytes[i] == b'x' { b'y' } else { b'x' };
            String::from_utf8(bytes).unwrap()
        })
        .collect();
    damaged.push(text.replace("kept:1:", "kept:2:"));
    for line in body.lines() {
        damaged.push(framed(&body.replace(&format!("{line}\n"), "")));
        damaged.push(framed(&format!("{body}{line}\n")));
    }
    for (from, to) in [
        ("id=6964", "id="),
        ("id=6964", "id=ff"),
        ("id=6964", "id=+a"),
        ("place=37", "place=3037"),
        ("since=30", "since=2d30"),
        ("close_until=39", "close_until=3939"),
        ("phase=446f6e65", "phase=53656e64"),
        ("seen=31", "seen=32"),
        ("answer=2b", "answer="),
    ] {
        assert!(body.contains(from), "{from}");
        damaged.push(framed(&body.replacen(from, to, 1)));
    }
    let more = framed(&format!("{body}future=616263\n"));
    let mut plain = Record::new("a".into(), "b".into(), String::new(), -1, 5, String::new());
    let first = encode(&plain);
    plain.phase = Phase::Failed;
    plain.refusal = Some(Failure::default());
    (vec![text, more, first, encode(&plain)], damaged)
}

#[test]
fn a_record_is_read_as_written_or_not_at_all() {
    let (whole, damaged) = texts();
    assert_eq!(decode(&whole[0]), Some(full()));
    assert_eq!(decode(&whole[1]), Some(full()));
    for text in &whole[2..] {
        assert_eq!(encode(&decode(text).unwrap()), *text);
    }
    for text in damaged {
        assert_eq!(decode(&text), None, "{text}");
    }
}

#[test]
fn a_request_over_the_limit_fails_without_a_record() {
    let send = |request: usize, closing: usize| {
        let mut record = Record::new(
            "a".into(),
            "buy".into(),
            String::new(),
            0,
            9,
            "x".repeat(request),
        );
        record.closing = Some("x".repeat(closing));
        Machine::default().step(
            Input::Send {
                record,
                queue: false,
                now: 0,
            },
            0.0,
        )
    };
    assert!(matches!(&send(LIMIT - 5, 5)[0], Effect::Save(_)));
    let over = send(LIMIT - 5, 6);
    assert!(
        matches!(&over[..], [Effect::Tell { outcome: Outcome::Failed(f), .. }] if f.code == "storage")
    );
}

/// Each replaces one text of `kept.js`.
const SEEDED: [(&str, &str); 10] = [
    ("&& p.record.phase !== 'Done'", ""),
    ("if (now < r.since - 60000)", "if (false)"),
    ("if (o.mark) this.unmark(o);", ""),
    ("o.saved = false;", ""),
    ("else o.removing = true;", ""),
    ("else if (o.told) o.hidden = true;", ""),
    ("&& (r.phase !== 'Lost' || !o.call)", ""),
    ("|| type === 'Time'", ""),
    ("Math.floor(half * random)", "Math.floor(random)"),
    ("effects.push({ type: 'Cancel', id: r.id });", ""),
];

#[test]
fn the_web_machine_takes_the_same_steps() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = fs::read_to_string(root.join("../../web/src/kept.js")).unwrap();
    let dir = std::env::temp_dir().join(format!("exact-kept-web-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (whole, damaged) = texts();
    let mut lines = vec![format!(r#"{{"whole":{whole:?},"damaged":{damaged:?}}}"#)];
    for seed in 1..=400 {
        let mut sim = Sim::new(seed, Server::Sound, true);
        sim.run(150).unwrap();
        lines.append(sim.trace.as_mut().unwrap());
    }
    fs::write(dir.join("steps"), lines.join("\n")).unwrap();
    let run = |name: String, source: String| {
        let machine = dir.join(name);
        fs::write(&machine, source).unwrap();
        let mut node = Command::new("node");
        node.arg(root.join("tests/web.mjs"))
            .arg(machine)
            .arg(dir.join("steps"));
        let output = node.output().expect("node runs");
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let (same, why) = run("kept.mjs".into(), source.clone());
    assert!(same, "{why}");
    for (i, (from, to)) in SEEDED.iter().enumerate() {
        assert_eq!(source.matches(from).count(), 1, "{from}");
        let (same, why) = run(format!("seeded-{i}.mjs"), source.replace(from, to));
        assert!(!same, "not caught: {from}");
        assert!(why.contains("AssertionError"), "{from}: {why}");
    }
    let _ = fs::remove_dir_all(dir);
}
