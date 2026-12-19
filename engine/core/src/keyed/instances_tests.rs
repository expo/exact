use super::*;
use alloc::{format, string::ToString, vec};

fn site(map: &mut Instances<u32>, key: &str) {
    map.bind(key.into(), 0, &Context::default());
}

#[test]
fn staged_fields_keep_the_rendered_entries() {
    let mut live = Instances::default();
    let mut render = Instances::default();
    for slot in 0..64 {
        live.set_fields(SlotId::initial(slot), vec![(Field::Role, Some(slot))]);
    }
    for slot in 32..96 {
        render.set_fields(SlotId::initial(slot), vec![(Field::Role, Some(slot + 100))]);
    }
    let old = SlotId::initial(7);
    let fresh = SlotId {
        generation: 1,
        ..old
    };
    let updated = SlotId::initial(35);
    render.set_fields(fresh, vec![(Field::Role, Some(107))]);
    let staged = live.staged(&[], &[old, updated], render.clone());
    assert!(staged.fields(old).is_empty());
    assert_eq!(live.fields(old)[0].1, Some(7));
    assert_eq!(live.fields(updated)[0].1, Some(35));
    assert_eq!(staged.fields(fresh)[0].1, Some(107));
    assert_eq!(staged.fields(updated)[0].1, Some(135));
    for (key, entry) in render.fields.iter() {
        assert!(core::ptr::eq(staged.fields.get(key).unwrap(), entry));
    }
}

/// A patch removes what a replaced prefix holds, a path separator apart, but for what
/// the render holds, and keeps keys that only share the prefix's text.
#[test]
fn a_patch_replaces_under_its_prefixes_only() {
    let mut live = Instances::default();
    for key in [
        "/0:3:a/b",
        "/0:3:a/b/1",
        "/0:3:a/b/1/0:2:k1/0",
        "/0:3:a/bc",
        "/0/2",
    ] {
        site(&mut live, key);
    }
    let mut render = Instances::default();
    site(&mut render, "/0:3:a/b/1");
    let before = live.clone();
    live.patch(&["/0:3:a/b".into()], &[], render);
    let held: Vec<_> = live.sites.keys().map(|k| format!("{k}")).collect();
    assert_eq!(held, ["/0/2", "/0:3:a/b/1", "/0:3:a/bc"]);
    assert_eq!(
        before.sites.len(),
        5,
        "the instances a patch began from stand"
    );
}

/// Cost law: staging one occurrence's render over n held occurrences copies at most
/// 2·(1.45 log2 n + 2) index nodes, at 1,000 and at 8,000 occurrences, and shares
/// every other. The seed stages by copying every entry, and the same check refuses it.
#[test]
fn staging_one_occurrence_copies_only_its_paths() {
    for seed in [false, true] {
        let mut refused = 0;
        for n in [1_000usize, 8_000] {
            let mut live = Instances::<u32>::default();
            for i in 0..n {
                site(&mut live, &format!("/0:{}:{i}/0", i.to_string().len()));
            }
            let id = (n / 2).to_string();
            let key = format!("/0:{}:{id}/0", id.len());
            let mut render = Instances::default();
            site(&mut render, &key);
            let replaced = vec![format!("/0:{}:{id}", id.len())];
            let next = if seed {
                let mut copied = Instances::default();
                for (k, v) in live.sites.iter() {
                    copied.sites.insert(Rc::from(&**k), v.clone());
                }
                copied.patch(&replaced, &[], render);
                copied
            } else {
                live.staged(&replaced, &[], render)
            };
            let log = usize::BITS - n.leading_zeros();
            let bound = 2 * (log as usize * 3 / 2 + 2);
            if next.copied_from(&live) > bound {
                refused += 1;
            }
            assert_eq!(next.sites.len(), n);
        }
        assert_eq!(refused, if seed { 2 } else { 0 }, "seed={seed}");
    }
}

#[test]
fn drop_under_handles_inline_and_overflow_sets_with_shared_frame_addresses() {
    let mut live = Instances::<u32>::default();
    let prev = Instances::<u32>::default();
    let writes = LocalWrites::<u32>::new();
    let root_ctx = Context::default();

    // Populate >4 keys under `/0:1:a` (exercises overflow path) and 2 keys under `/0:1:b` (inline path).
    let mut ctx_a0 = Context::default();
    for i in 0..7u32 {
        let addr = format!("/0:1:a/{i}");
        let ctx = live
            .enter_in(
                &prev,
                &writes,
                &root_ctx,
                addr.clone(),
                Some(i),
                Some(i as usize),
                None,
                || {
                    let mut m = BTreeMap::new();
                    m.insert(0, i * 10);
                    Ok::<_, ()>(m)
                },
            )
            .unwrap();
        if i == 0 {
            ctx_a0 = ctx.clone();
        }
        live.bind(addr, i, &ctx);
    }
    for i in 0..2u32 {
        let addr = format!("/0:1:b/{i}");
        let ctx = live
            .enter_in(
                &prev,
                &writes,
                &root_ctx,
                addr.clone(),
                None,
                None,
                None,
                || Ok::<_, ()>(BTreeMap::new()),
            )
            .unwrap();
        live.bind(addr, 100 + i, &ctx);
    }
    live.make("/0:1:tab".into());
    assert!(live.made("/0:1:tab"));
    assert_eq!(
        ctx_a0.owner_slot(0).map(|(a, v)| (a.to_string(), *v)),
        Some(("/0:1:a/0".into(), 0))
    );

    let mut render = Instances::<u32>::default();
    site(&mut render, "/0:1:a/2");
    let next = live.staged(&["/0:1:a".into(), "/0:1:b".into()], &[], render);
    assert!(next.site("/0:1:a/2").is_some());
    assert!(next.site("/0:1:a/0").is_none());
    assert!(next.site("/0:1:a/6").is_none());
    assert!(next.site("/0:1:b/0").is_none());
    assert!(next.made("/0:1:tab"));
    assert_eq!(live.sites.len(), 9);
}
