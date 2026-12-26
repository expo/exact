//! The beside plan: the rows stand in a condition inside the one occurrence of an outer
//! region. A relabel shows or hides a text on each side of them, and one in four takes the
//! rows away until the next.
use super::*;

pub(super) fn source() -> String {
    replaced(
        &super::source(Variant::Parent),
        &[(
            "      for item in list key=item.id:\n        Counter(item=item)\n",
            "      for screen in [1] key=screen:\n        view:\n          if title.length % 2 == 1:\n            text \"before\"\n          text \"rows\"\n          if title.length % 4 != 3:\n            for item in list key=item.id:\n              Counter(item=item)\n          if title.length % 2 == 1:\n            text \"after\"\n",
        )],
    )
}

impl Model {
    /// Take an accepted relabel, which makes the title of four letters one longer. A row that
    /// leaves the scene loses its presses.
    pub(super) fn relabel(&mut self, variant: Variant) {
        self.labels += 1;
        self.hidden = variant == Variant::Beside && self.labels % 4 == 3;
        if self.hidden {
            self.counts.clear();
        }
    }
}
