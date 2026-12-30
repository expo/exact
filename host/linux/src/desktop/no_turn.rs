//! The place of `turn` in an app that does not read the orientation.

pub(super) enum Door {}

impl Door {
    pub fn follow(&self) -> u32 {
        match *self {}
    }
}
