//! The members of a toolbar or a grid, and where each stands (LLP 1172.011 E6).
use exact_core_engine::recovery::{FocusCell, Step};
use exact_scene::Role;

/// The roles that have keys of their own, so a group inside another is no part of it.
pub(crate) fn boundary(role: Role) -> bool {
    matches!(
        role,
        Role::Toolbar | Role::Grid | Role::Tablist | Role::Radiogroup | Role::Menu | Role::Dialog
    )
}

/// The step of a key, by its `KeyboardEvent.key`.
pub(crate) fn step(key: &str) -> Option<Step> {
    Some(match key {
        "ArrowLeft" => Step::Left,
        "ArrowRight" => Step::Right,
        "ArrowUp" => Step::Up,
        "ArrowDown" => Step::Down,
        "Home" => Step::Home,
        "End" => Step::End,
        _ => return None,
    })
}

/// Where an element stands in its group, with the sides of its cell.
#[derive(Clone, Copy, Default)]
pub(crate) struct Place {
    row: Option<u32>,
    cell: Option<(u32, (f64, f64))>,
    selected: bool,
}

impl Place {
    pub fn child(
        self,
        id: u32,
        role: Role,
        selected: bool,
        sides: impl FnOnce() -> (f64, f64),
    ) -> Self {
        let mut place = self;
        place.selected |= selected;
        match role {
            Role::Row => {
                place.row = Some(id);
                place.cell = None;
            }
            Role::Gridcell | Role::Columnheader | Role::Rowheader
                if place.row.is_some() && place.cell.is_none() =>
            {
                place.cell = Some((id, sides()));
            }
            _ => (),
        }
        place
    }
}

/// The controls of a toolbar or a grid that keys reach, in order.
pub(crate) struct Group<T> {
    grid: bool,
    pub cells: Vec<FocusCell>,
    last: Option<u32>,
    pub stops: Vec<T>,
    /// The members that `aria-hidden` keeps from the keys and from Tab.
    pub hidden: Vec<T>,
    /// The first stop of a grid that shows as selected.
    pub selected: Option<usize>,
}

impl<T> Group<T> {
    pub fn new(grid: bool) -> Self {
        Self {
            grid,
            cells: Vec::new(),
            last: None,
            stops: Vec::new(),
            hidden: Vec::new(),
            selected: None,
        }
    }

    /// Add the control `node`. In a grid, one outside the cells is no member.
    pub fn add(&mut self, place: Place, node: u32, target: T, hidden: bool) {
        let (row, (id, (left, right))) = match (self.grid, place.row, place.cell) {
            (true, Some(row), Some(cell)) => (row, cell),
            (true, ..) => return,
            (false, ..) => (0, (node, (0., 0.))),
        };
        if hidden {
            self.hidden.push(target);
            return;
        }
        if self.last != Some(id) {
            self.cells.push(FocusCell {
                row,
                count: 0,
                left,
                right,
            });
            self.last = Some(id);
        }
        self.cells.last_mut().unwrap().count += 1;
        if self.grid && place.selected && self.selected.is_none() {
            self.selected = Some(self.stops.len());
        }
        self.stops.push(target);
    }
}
