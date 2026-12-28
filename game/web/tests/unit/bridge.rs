use super::*;

fn packet(payload: usize, seed_after_transfer: bool) {
    let rows = vec![HostRecord::new(0, "packet", &vec![0; payload])];
    let mut session = Session::new(0, 0);
    if seed_after_transfer {
        session.output = data::encode(&rows);
    } else {
        write(&mut session, &mut rows.into(), &mut Default::default());
    }
    assert!(
        session.output.len() <= 65_536,
        "the whole packet is bounded before transfer"
    );
    let rows: Vec<HostRecord> = data::decode(&session.output).unwrap();
    assert_eq!(rows[0].kind, u8::from(payload > 65_517) * 4);
}

#[test]
fn whole_packet_crosses_at_its_limit_and_is_refused_one_byte_over() {
    packet(65_517, false);
    packet(65_518, false);
}

#[test]
fn seeded_packet_limit_checked_after_transfer_is_refused() {
    assert!(std::panic::catch_unwind(|| packet(65_518, true)).is_err());
}
fn split(seed: bool) {
    let mut s = Session::new(0, 0);
    let mut held = Default::default();
    let mut queue: VecDeque<_> = (0..16)
        .map(|i| HostRecord::new(0, &i.to_string(), &data::encode(&"x".repeat(4096))))
        .chain([
            HostRecord::new(0, "small", &data::encode(&7u32)),
            HostRecord::new(5, "", &[]),
        ])
        .collect();
    let mut rows = Vec::new();
    while !queue.is_empty() {
        write(&mut s, &mut queue, &mut held);
        rows.extend(data::decode::<Vec<HostRecord>>(&s.output).unwrap());
        if seed {
            queue.clear();
        }
    }
    assert_eq!(
        rows.iter().filter(|r| r.kind == 0).count(),
        17,
        "every queued row crosses"
    );
    assert_eq!(
        rows.last().unwrap().kind,
        5,
        "snapshot ends after its last row"
    );
}
#[test]
fn split_packets_and_the_lost_tail_seed() {
    split(false);
    assert!(std::panic::catch_unwind(|| split(true)).is_err());
}
fn aggregate(seed: bool) {
    let mut s = Session::new(0, 0);
    let mut held = Default::default();
    let mut transferred = Vec::new();
    for i in 0..64 {
        let row = HostRecord::new(0, &i.to_string(), &data::encode(&"x".repeat(4096)));
        if seed {
            s.output = data::encode(&vec![row]);
        } else {
            write(&mut s, &mut VecDeque::from([row]), &mut held);
        }
        transferred.extend(data::decode::<Vec<HostRecord>>(&s.output).unwrap());
    }
    let bytes: usize = transferred
        .iter()
        .filter(|r| r.kind == 0)
        .map(|r| r.payload.len())
        .sum();
    assert!(
        bytes <= 262_144,
        "the encoded record is bounded before transfer"
    );
    assert_eq!(transferred.last().unwrap().kind, 4);
    let mut queue = VecDeque::from([HostRecord::new(0, "63", &data::encode(&"small".to_owned()))]);
    write(&mut s, &mut queue, &mut held);
    assert_eq!(
        data::decode::<Vec<HostRecord>>(&s.output).unwrap()[0].kind,
        0
    );
    let prior = held.clone();
    let mut queue = VecDeque::from([HostRecord::new(0, "63", &data::encode(&"x".repeat(4096)))]);
    write(&mut s, &mut queue, &mut held);
    assert_eq!(
        (held.0, held.1),
        (prior.0, prior.1),
        "refusal retains the last accepted encoding"
    );
}
#[test]
fn aggregate_is_checked_before_transfer_and_later_smaller_values_cross() {
    aggregate(false);
    assert!(std::panic::catch_unwind(|| aggregate(true)).is_err());
}
