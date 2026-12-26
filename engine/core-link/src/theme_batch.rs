//! A dynamic parse pass borrows one immutable plan. Keep its table for the
//! pass, but bind it only during the row setter, just as for a single parse.
use exact_kernel_style::style::theme;
use exact_plan::Plan;
use std::cell::RefCell;

struct Batch {
    plan: *const Plan,
    /// The tuple of modes the pass reads now, and the table of each it has read.
    tuple: usize,
    tables: Vec<Option<theme::Table>>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Batch>> = const { RefCell::new(None) };
}

pub(crate) struct Guard(Option<Batch>);

impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE.replace(self.0.take());
    }
}

pub(crate) fn enter(plan: &Plan) -> Option<Guard> {
    // Admission can call back into another plan. The pointer is only compared
    // while this borrow is live, and is never dereferenced.
    let batch = || Batch {
        plan,
        tuple: 0,
        tables: Vec::new(),
    };
    (!ACTIVE.with_borrow(|active| active.as_ref().is_some_and(|b| std::ptr::eq(b.plan, plan))))
        .then(|| Guard(ACTIVE.replace(Some(batch()))))
}

pub(crate) fn run(plan: &Plan, parse: &mut dyn FnMut()) {
    let _guard = enter(plan);
    parse();
}

pub(crate) fn bind(plan: &Plan) -> theme::ThemeScope {
    ACTIVE.with_borrow_mut(|active| {
        let Some(batch) = active.as_mut().filter(|b| std::ptr::eq(b.plan, plan)) else {
            return theme::bind(&super::plan_theme_table(plan, 0));
        };
        let tuple = batch.tuple;
        if batch.tables.len() <= tuple {
            batch.tables.resize(tuple + 1, None);
        }
        let build = || super::plan_theme_table(plan, tuple);
        theme::bind(batch.tables[tuple].get_or_insert_with(build))
    })
}

/// Parse with each colour as `tuple` has it.
#[cfg(exact_theme_modes)]
pub(super) fn at<R>(plan: &Plan, tuple: usize, parse: impl FnOnce() -> R) -> R {
    struct Default;
    impl Drop for Default {
        fn drop(&mut self) {
            ACTIVE.with_borrow_mut(|active| {
                if let Some(batch) = active {
                    batch.tuple = 0;
                }
            });
        }
    }
    let _guard = enter(plan);
    ACTIVE.with_borrow_mut(|active| active.as_mut().expect("the pass above").tuple = tuple);
    let _default = Default;
    parse()
}
