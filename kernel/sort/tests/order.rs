use exact_sort::SmallSort;

/// Every length around the change of method, over few enough keys that many are equal.
#[test]
fn it_agrees_with_the_standard_stable_sort() {
    let mut seed = 1u32;
    for len in (0..70).chain([255, 256, 257, 1_000]) {
        for keys in [1, 3, 40, 100_000] {
            let rows: Vec<(u32, usize)> = (0..len)
                .map(|place| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    ((seed >> 8) % keys, place)
                })
                .collect();
            let mut expected = rows.clone();
            expected.sort_by_key(|row| row.0);
            let mut by_key = rows.clone();
            by_key.small_sort_by_key(|row| row.0);
            assert_eq!(by_key, expected, "{len} rows of {keys} keys");
            let mut by = rows.clone();
            by.small_sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(by, expected);
            expected.reverse();
            expected.small_sort();
            let mut whole = rows;
            whole.sort();
            assert_eq!(expected, whole);
        }
    }
}

/// These orders take the paths that move rows before any merge. Keys repeat, so a
/// reversal that ignored equal keys would swap them.
#[test]
fn nearly_ordered_and_descending_rows_keep_equal_keys_in_order() {
    for len in [16, 17, 40, 400] {
        let up: Vec<usize> = (0..len).map(|at| at / 2).collect();
        let down: Vec<usize> = up.iter().rev().copied().collect();
        let (mut last_first, mut first_last) = (up.clone(), up.clone());
        last_first.rotate_right(1);
        first_last.rotate_left(1);
        // The last row belongs between its equal and the row after it, a quarter of the way in.
        let mut quarter_last = up.clone();
        quarter_last[len / 4 | 1..].rotate_left(1);
        let swapped: Vec<usize> = (0..len).map(|at| (at ^ 1) / 3).collect();
        // A descent that ends early, two batches, and an insertion before a later swap.
        let (mut descent, mut batches, mut both) = (up.clone(), up.clone(), up.clone());
        descent[..len / 2].copy_from_slice(&(0..len / 2).rev().collect::<Vec<_>>());
        batches.rotate_left(len / 2);
        both[..len / 2].rotate_right(1);
        both.swap(len - 1, len - 3);
        for keys in [
            up,
            down,
            last_first,
            first_last,
            quarter_last,
            swapped,
            descent,
            batches,
            both,
        ] {
            let mut rows: Vec<_> = keys.into_iter().zip(0..).collect();
            let mut expected: Vec<(usize, i32)> = rows.clone();
            expected.sort_by_key(|row| row.0);
            rows.small_sort_by_key(|row| row.0);
            assert_eq!(rows, expected);
        }
    }
}

/// A comparison can be slow, so these orders must not cost more calls than the counts here.
#[test]
fn ordered_and_nearly_ordered_rows_avoid_repeated_comparisons() {
    let calls = |rows: &mut [u32]| {
        let mut calls = 0;
        rows.small_sort_by(|a, b| {
            calls += 1;
            a.cmp(b)
        });
        assert!(rows.is_sorted());
        calls
    };
    assert_eq!(calls(&mut [2, 1]), 1);
    assert_eq!(calls(&mut [1, 2, 3]), 2);
    assert_eq!(calls(&mut [3, 2, 1]), 3);
    let mut rows: Vec<_> = (0..100).collect();
    assert_eq!(calls(&mut rows), 99);
    rows.swap(49, 50);
    assert_eq!(calls(&mut rows), 100);
    rows.reverse();
    assert_eq!(calls(&mut rows), 99);
    // One row moved to the end is placed by halving, not by comparing it with every row.
    rows.rotate_left(1);
    assert_eq!(calls(&mut rows), 107);
    // A tie ends the descent, and only the rows after it are left to place.
    rows.reverse();
    rows[99] = 1;
    assert_eq!(calls(&mut rows), 108);
    // Two batches merge as they stand. An insertion first would split the second one.
    let mut rows: Vec<_> = (50..100).chain(0..50).collect();
    assert_eq!(calls(&mut rows), 151);
    // Pairs of equal keys in descending order need many long insertions, so they must merge.
    let mut rows: Vec<_> = (0..100).rev().map(|at| at / 2).collect();
    assert_eq!(calls(&mut rows), 367);
}
