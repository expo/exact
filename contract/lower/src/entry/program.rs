//! Who owns the view that a pass reads.

use contract_types::Checked;

/// A checked program to lower. `chrome`, `a11y-merge` and a `var(--token)` that a call passes on
/// rewrite its expanded view, which can take most of a compile's memory.
pub enum Program<'c, 'a> {
    /// The caller reads the view again, so a rewrite takes a copy.
    Kept(&'c Checked<'a>),
    /// Lowering may consume the expansion and its types. The root span and resource
    /// declarations remain for page diagnostics.
    Spent(&'c mut Checked<'a>),
}

impl<'c, 'a> From<&'c Checked<'a>> for Program<'c, 'a> {
    fn from(checked: &'c Checked<'a>) -> Self {
        Self::Kept(checked)
    }
}

impl<'c, 'a> From<&'c mut Checked<'a>> for Program<'c, 'a> {
    fn from(checked: &'c mut Checked<'a>) -> Self {
        Self::Spent(checked)
    }
}

impl<'a> Program<'_, 'a> {
    pub(super) fn checked(&self) -> &Checked<'a> {
        match self {
            Self::Kept(checked) => checked,
            Self::Spent(checked) => checked,
        }
    }
}

/// The program of a pass, or the copy that the pass rewrites.
pub(super) enum Held<'c, 'a> {
    Program(Program<'c, 'a>),
    Copy(Box<Checked<'a>>),
}

impl<'a> Held<'_, 'a> {
    pub(super) fn checked(&self) -> &Checked<'a> {
        match self {
            Self::Program(program) => program.checked(),
            Self::Copy(checked) => checked,
        }
    }

    pub(super) fn input(&mut self) -> Program<'_, 'a> {
        match self {
            Self::Program(Program::Kept(checked)) => Program::Kept(checked),
            Self::Program(Program::Spent(checked)) => Program::Spent(checked),
            Self::Copy(checked) => Program::Spent(checked),
        }
    }

    /// Free the nodes, if this compile alone reads them.
    pub(super) fn forget_view(&mut self) {
        if let Some(own) = self.own() {
            own.expanded.root.view = Default::default();
        }
    }

    /// The program, if this compile alone reads its view.
    pub(super) fn own(&mut self) -> Option<&mut Checked<'a>> {
        match self.input() {
            Program::Kept(_) => None,
            Program::Spent(checked) => Some(checked),
        }
    }
}
