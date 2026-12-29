//! The driver's layout session.
use exact_layout::LayoutSession;

/// The session between two flushes. Dropping the driver takes it out.
pub(super) struct DriverJob(pub(super) Option<LayoutSession>);
impl core::ops::Deref for DriverJob {
    type Target = LayoutSession;
    fn deref(&self) -> &Self::Target {
        self.0.as_ref().expect("open layout session")
    }
}
impl core::ops::DerefMut for DriverJob {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut().expect("open layout session")
    }
}
