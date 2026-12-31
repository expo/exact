use std::cell::RefCell;

/// State held on an app struct between source calls (LLP 1279.000 D2).
///
/// Calls take turns on the library's one thread and another call can run at each `.await`.
/// `State` therefore lends its value only to a synchronous closure or gives out a clone, so no
/// borrow can last across an `.await`. It is not `Sync`.
///
/// ```compile_fail
/// use exact_app::State;
/// fn need_sync<T: Sync>() {}
/// need_sync::<State<u32>>();
/// ```
///
/// ```compile_fail
/// use exact_app::State;
/// fn escape(s: &State<String>) -> &String {
///     s.with(|v| v)
/// }
/// ```
#[derive(Debug)]
pub struct State<T>(RefCell<T>);

impl<T: Default> Default for State<T> {
    fn default() -> Self {
        Self(RefCell::new(T::default()))
    }
}

impl<T> State<T> {
    pub const fn new(value: T) -> Self {
        Self(RefCell::new(value))
    }

    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.0.borrow().clone()
    }

    pub fn set(&self, value: T) {
        *self.0.borrow_mut() = value;
    }

    pub fn replace(&self, value: T) -> T {
        std::mem::replace(&mut *self.0.borrow_mut(), value)
    }

    pub fn take(&self) -> T
    where
        T: Default,
    {
        std::mem::take(&mut *self.0.borrow_mut())
    }

    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.0.borrow())
    }

    pub fn with_mut<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::State;

    #[test]
    fn state_reads_writes_and_lends_without_holding_borrows() {
        let count = State::<u32>::default();
        assert_eq!(count.get(), 0);
        count.set(3);
        assert_eq!(count.get(), 3);
        assert_eq!(count.replace(5), 3);
        assert_eq!(count.with(|n| *n * 2), 10);
        let next = count.with_mut(|n| {
            *n += 1;
            *n
        });
        assert_eq!(next, 6);
        assert_eq!(count.take(), 6);
        assert_eq!(count.get(), 0);
    }
}
