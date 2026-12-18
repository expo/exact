//! Event arguments and action bodies are kept only once they run and lowered with exact capacity.
use exact_core_eval::{lower, Step};
use exact_core_regions::mounted::Bodies;
use exact_plan::{Code, Opcode, Plan};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;

// Per thread, so the other tests of this binary do not count.
thread_local! {
    static CALLS: Cell<usize> = const { Cell::new(0) };
    static LIVE: Cell<isize> = const { Cell::new(0) };
}
fn count(calls: usize, live: isize) {
    CALLS.with(|c| c.set(c.get() + calls));
    LIVE.with(|c| c.set(c.get() + live));
}
fn counted() -> (usize, isize) {
    (CALLS.with(Cell::get), LIVE.with(Cell::get))
}

struct Counting;
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count(1, l.size() as isize);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        count(0, -(l.size() as isize));
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        count(1, size as isize - l.size() as isize);
        unsafe { System.realloc(p, l, size) }
    }
}
#[global_allocator]
static ALLOC: Counting = Counting;

/// `n` returning a number, after `k` dropped strings: `k * 2 + 2` steps.
fn body(n: u32, k: u32) -> Vec<u8> {
    let mut b = Vec::new();
    for _ in 0..k {
        b.push(Opcode::Str as u8);
        b.extend(0u32.to_le_bytes());
        b.push(Opcode::Pop as u8);
    }
    b.push(Opcode::Number as u8);
    b.extend(f64::from(n).to_bits().to_le_bytes());
    b.push(Opcode::Return as u8);
    b
}

fn push_code(plan: &mut Plan, bytes: &[u8]) -> Code {
    let code = plan.code.to_mut();
    let offset = code.len() as u32;
    code.extend_from_slice(bytes);
    Code {
        offset,
        len: bytes.len() as u32,
    }
}

fn same(a: &[Step], b: &[Step]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.pc == b.pc && a.operand == b.operand)
}

#[test]
fn a_body_is_kept_only_after_its_first_use_and_then_reused() {
    let mut plan = Plan::default();
    let spans: Vec<_> = (0..1000)
        .map(|i| push_code(&mut plan, &body(i, i % 7)))
        .collect();
    let live = counted().1;
    let bodies = Bodies::new(lower);
    assert_eq!(counted().1 - live, 0, "boot keeps no steps");
    let first = bodies.resolve(&plan, spans[41]).unwrap();
    assert!(same(&first, &lower(plan.code(spans[41])).unwrap()));
    // The cache holds the one other reference.
    assert_eq!(Rc::strong_count(&first), 2);
    let live = counted().1;
    let again = bodies.resolve(&plan, spans[41]).unwrap();
    assert!(Rc::ptr_eq(&first, &again));
    assert_eq!(counted().1 - live, 0, "a second run lowers nothing");
}

#[test]
fn malformed_and_unconfigured_bodies_refuse_resolution() {
    let mut plan = Plan::default();
    let ok = push_code(&mut plan, &body(1, 1));
    let bad_op = push_code(&mut plan, &[0xff]);
    let bad_jump = push_code(&mut plan, &[Opcode::Jump as u8, 0, 0, 0, 0]);
    let bodies = Bodies::new(lower);
    assert!(bodies.resolve(&plan, bad_op).is_err());
    assert!(bodies.resolve(&plan, bad_jump).is_err());
    assert!(Bodies::default().resolve(&plan, ok).is_err());
}

#[test]
fn lower_allocates_exact_capacity_without_growing() {
    let bytes = body(7, 40);
    let (calls, _) = counted();
    let steps = lower(&bytes).unwrap();
    assert_eq!(counted().0 - calls, 1, "one exact allocation per body");
    assert_eq!(steps.len(), 82);
    assert_eq!(steps.capacity(), steps.len());
}

static LOWERED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
fn counting(bytes: &[u8]) -> Result<Vec<Step>, String> {
    LOWERED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    lower(bytes)
}

#[test]
fn duplicate_spans_share_one_lowered_slice() {
    let mut plan = Plan::default();
    let shared = body(7, 3);
    let other = body(8, 1);
    let first = push_code(&mut plan, &shared);
    let second = push_code(&mut plan, &other);
    let duplicate = push_code(&mut plan, &shared);
    let bodies = Bodies::new(counting);
    let a = bodies.resolve(&plan, first).unwrap();
    let b = bodies.resolve(&plan, second).unwrap();
    let c = bodies.resolve(&plan, duplicate).unwrap();
    assert!(Rc::ptr_eq(&a, &c));
    assert!(!Rc::ptr_eq(&a, &b));
    assert_eq!(LOWERED.load(std::sync::atomic::Ordering::Relaxed), 2);
}
