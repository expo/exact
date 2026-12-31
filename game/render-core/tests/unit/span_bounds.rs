//! Full batches use chunk endpoints; partial batches still select exact entries.
use super::*;

#[cfg_attr(not(debug_assertions), allow(clippy::needless_update))]
fn list(size: u32, seed: bool) -> List {
    let owner = |i| {
        Owner::Entity(exact_game_core::Entity {
            index: i,
            generation: 0,
        })
    };
    let chunks = (0..size / CHUNK)
        .map(|c| Chunk {
            id: c,
            entries: (c * CHUNK..(c + 1) * CHUNK)
                .map(|i| Entry((i as u64 / 2, owner(i), 0), i))
                .collect(),
        })
        .collect();
    List {
        chunks,
        len: size,
        search_full_chunks: seed,
        ..List::default()
    }
}

fn check(size: u32, seed: bool) -> Result<(), String> {
    let list = list(size, seed);
    let spans = list.spans(&(0..u64::MAX));
    if spans.iter().map(|(a, b)| b - a).sum::<u32>() != size {
        return Err("full batch lost entries".into());
    }
    #[cfg(debug_assertions)]
    if list.span_searches.get() != 0 {
        return Err(format!(
            "full chunk searched {} entries",
            list.span_searches.get()
        ));
    }
    for keys in [
        0..1,
        1..1,
        255..257,
        257..size as u64,
        size as u64..u64::MAX,
    ] {
        let got: Vec<_> = list
            .spans(&keys)
            .into_iter()
            .flat_map(|(a, b)| a..b)
            .collect();
        let expected: Vec<_> = (0..size)
            .filter(|i| keys.contains(&(*i as u64 / 2)))
            .collect();
        if got != expected {
            return Err("partial batch changed its entries".into());
        }
    }
    Ok(())
}

#[test]
fn prefixes_skip_repeated_records_across_chunks() {
    assert_eq!(List::prefixes(None).next(), None);
    for size in [1024, 8192] {
        let mut list = list(size, false);
        let keys = [0, 7, 1 << 27, u32::MAX];
        for entry in list.chunks.iter_mut().flat_map(|c| &mut c.entries) {
            let i = entry.1;
            let group = match i {
                0 => 0,
                1..CHUNK => 1,
                _ if i == size - 1 => 3,
                _ => 2,
            };
            entry.0 .0 = u64::from(keys[group]) << 32 | u64::from(i);
        }
        assert!(List::prefixes(Some(&list)).eq(keys));
        assert!(list.prefixes.get().is_none());
        #[cfg(debug_assertions)]
        {
            // One directory search and one in-chunk search per occupied prefix.
            let limit = u64::from(size.ilog2() + 2) * keys.len() as u64;
            let bounded = || (1..=limit).contains(&list.planning_work());
            assert!(bounded(), "{}", list.planning_work());
            // Refuse missing counts as well as a scan that finds the same keys.
            list.planning_steps.set(0);
            assert!(!bounded());
            let mut last = None;
            let scan = list
                .chunks
                .iter()
                .flat_map(|c| &c.entries)
                .filter_map(|entry| {
                    list.planning_step();
                    let key = (entry.0 .0 >> 32) as u32;
                    (last.replace(key) != Some(key)).then_some(key)
                });
            assert!(scan.eq(keys));
            assert!(!bounded());
        }
    }
}

#[test]
fn complete_and_partial_chunks_preserve_the_exact_order() {
    for n in [1024, 8192] {
        check(n, false).unwrap();
    }
}
#[test]
#[cfg(debug_assertions)]
fn seeded_full_chunk_search_is_refused() {
    for n in [1024, 8192] {
        let error = check(n, true).unwrap_err();
        assert!(error.contains("full chunk searched"));
        eprintln!("refused N={n}: {error}");
    }
}

#[test]
fn prefixes_reuse_complete_walks_until_order_edits() {
    let mut records = List::default();
    let mut chunks = Chunks::default();
    let mut order = Mirror::new(&[0; 4]);
    let entry = |index: u32, prefix: u32| {
        let owner = Owner::Entity(exact_game_core::Entity {
            index,
            generation: 0,
        });
        Entry((u64::from(prefix) << 32, owner, 0), index)
    };
    let check = |records: &List, expected: &[u32]| {
        let walk = || List::prefixes(Some(records));
        assert!(walk().take(5).eq(expected.iter().copied().take(5)));
        assert!(records.prefixes.get().is_none());
        assert!(walk().eq(expected.iter().copied()));
        assert_eq!(records.prefixes.get().unwrap().as_ref(), expected);
        #[cfg(debug_assertions)]
        let work = records.planning_work();
        for _ in 0..2 {
            assert!(walk().eq(expected.iter().copied()));
            #[cfg(debug_assertions)]
            assert_eq!(records.planning_work(), work);
        }
    };
    for (i, key) in [0, 1, 1, 2, 4, 6, u32::MAX].into_iter().enumerate() {
        records.insert(
            entry(i as u32, key),
            &mut chunks,
            &mut (),
            &mut order,
            false,
        );
    }
    check(&records, &[0, 1, 2, 4, 6, u32::MAX]);
    records.rekey(
        entry(4, 4),
        3 << 32,
        &mut chunks,
        &mut (),
        &mut order,
        false,
    );
    check(&records, &[0, 1, 2, 3, 6, u32::MAX]);
    records.rekey(
        entry(1, 1),
        7 << 32,
        &mut chunks,
        &mut (),
        &mut order,
        false,
    );
    check(&records, &[0, 1, 2, 3, 6, 7, u32::MAX]);
    records.remove(entry(3, 2), &mut chunks, &mut (), &mut order, false);
    check(&records, &[0, 1, 3, 6, 7, u32::MAX]);
    records.insert(entry(3, 5), &mut chunks, &mut (), &mut order, false);
    check(&records, &[0, 1, 3, 5, 6, 7, u32::MAX]);
}
