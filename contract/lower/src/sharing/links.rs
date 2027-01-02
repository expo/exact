//! The links of a long chain of derives (`contract_syntax::inline::linked`): one row for each
//! link of an instance, and the nesting of calls that reading them takes.
use super::MAX_SHARED_DEPTH;
use crate::{LowerError, Lowerer};
use contract_syntax::{inline::linked, Expr, Span};
use contract_types::{Ref, Scope, Ty};
use exact_plan::{ArmsId, Code};
use std::collections::HashMap;

/// The most of the [`MAX_SHARED_DEPTH`] calls that reading a link nests which the shared bodies
/// under it take. Past it they are written out.
const MAX_BODIES: usize = 12;

#[derive(Default)]
pub(crate) struct Links {
    /// By derive index: the calls that reading it nests.
    depths: HashMap<u32, usize>,
    /// By instance: the scope inside all of its links so far.
    scopes: HashMap<u32, Scope>,
    /// The instances by number, once a link asks.
    numbers: HashMap<u32, u32>,
    /// The calls that reading the deepest link around the node being lowered nests, or an
    /// author's `let` inside one.
    around: usize,
    /// Whether the value of a link is being compiled.
    compiling: bool,
}

impl Links {
    /// The scope of a shared body of `instance`, whose arm has `scope`: inside the links of the
    /// nearest instance around it that has some in the same arm. The value of a link takes no
    /// shared body that reads another: each would add to the calls between the two.
    pub(super) fn scope_around<'s>(
        &'s self,
        parents: &[Option<u32>],
        instance: u32,
        scope: &'s Scope,
    ) -> &'s Scope {
        if self.compiling || self.scopes.is_empty() {
            return scope;
        }
        let mut at = Some(instance);
        while let Some(i) = at {
            if let Some(inner) = self.scopes.get(&i) {
                let same_arm = inner.region_depth() == scope.region_depth();
                return if same_arm { inner } else { scope };
            }
            at = parents.get(i as usize).copied().flatten();
        }
        scope
    }

    fn enter(&mut self, index: u32, depth: usize) -> Around {
        self.depths.insert(index, depth);
        let around = self.around.max(depth);
        Around(std::mem::replace(&mut self.around, around))
    }
}

impl super::Sharing<'_> {
    /// How many shared bodies can nest in the one being compiled.
    pub(super) fn deepest_body(&self) -> usize {
        match self.links.compiling {
            true => MAX_BODIES,
            false => MAX_SHARED_DEPTH - self.links.around,
        }
    }

    /// The most calls that a shared body already emitted can nest here, with the links it reads.
    pub(super) fn deepest_row(&self) -> usize {
        match self.links.compiling {
            true => MAX_BODIES,
            false => MAX_SHARED_DEPTH,
        }
    }

    /// Count a read of the derive at `index` in the body being compiled.
    pub(crate) fn reads_derive(&mut self, index: u32) {
        if let Some(&depth) = self.links.depths.get(&index) {
            if let Some(body) = self.body_depths.last_mut() {
                *body = (*body).max(depth);
            }
        }
    }

    fn instance_numbered(&mut self, number: u32) -> Option<u32> {
        if self.links.numbers.is_empty() {
            let rows = self.instances.iter().enumerate();
            self.links.numbers = rows.map(|(i, row)| (row.number, i as u32)).collect();
        }
        self.links.numbers.get(&number).copied()
    }
}

/// What [`Lowerer::leave_link`] puts back.
pub(crate) struct Around(usize);

impl Lowerer<'_> {
    /// Emit the row of the link that the view `let` `name` holds and bind it in the scope
    /// returned. `None` for a `let` of the author's.
    #[inline(never)]
    pub(crate) fn enter_link(
        &mut self,
        name: &str,
        value: &Expr,
        span: Span,
        arm: Option<ArmsId>,
        scope: &Scope,
        locals: u16,
    ) -> Result<Option<(Scope, Around)>, LowerError> {
        let Some(derive) = linked(name) else {
            return Ok(None);
        };
        let number = derive.rsplit_once('#').and_then(|(_, n)| n.parse().ok());
        let instance = number.and_then(|n| self.sharing.instance_numbered(n));
        let instance = instance.unwrap_or(self.sharing.instance);
        let caller = std::mem::replace(&mut self.sharing.instance, instance);
        self.sharing.links.compiling = true;
        let (compiled, depth) = self.measured_code(value, scope, locals);
        self.sharing.links.compiling = false;
        let component = self.sharing.component();
        self.sharing.instance = caller;
        let (code, ty) = compiled?;
        if depth > MAX_SHARED_DEPTH {
            return Err(LowerError {
                id: "syntax-derive-depth",
                message: format!(
                    "`{}`{component} ends a chain of derives that is too long with the values that its props come from: compute it in the root component and pass the result",
                    derive.split('#').next().unwrap_or(derive)
                ),
                span,
            });
        }
        let (index, _) = self.push_unsettled_derive(derive.to_owned(), &ty, code, arm, span)?;
        let mut inner = scope.clone();
        inner.push(vec![(name.to_owned(), Ref::Derive(index), ty)]);
        let links = &mut self.sharing.links;
        links.scopes.insert(instance, inner.clone());
        Ok(Some((inner, links.enter(index, depth))))
    }

    /// The code and type of a `let`'s value, and the calls that reading the `let` nests.
    pub(crate) fn measured_code(
        &mut self,
        value: &Expr,
        scope: &Scope,
        locals: u16,
    ) -> (Result<(Code, Ty), LowerError>, usize) {
        self.sharing.body_depths.push(0);
        let compiled = self.sharing_general(|l| l.typed_code(value, scope, locals));
        let depth = self.sharing.body_depths.pop().unwrap() + 1;
        (compiled, depth)
    }

    /// Count the author's `let` at `index` with the links around it.
    pub(crate) fn enter_let(
        &mut self,
        name: &str,
        index: u32,
        depth: usize,
        span: Span,
    ) -> Result<Around, LowerError> {
        let links = &mut self.sharing.links;
        if links.around == 0 {
            // A chain can start from it further down.
            links.depths.insert(index, depth);
            return Ok(Around(0));
        }
        if depth > MAX_SHARED_DEPTH {
            return Err(LowerError {
                id: "syntax-derive-depth",
                message: format!(
                    "`let {}` ends a chain of values that is too long with the derives that it reads: join some of the `let`s, or compute the derives in the root component and pass the result",
                    name.split('#').next().unwrap_or(name)
                ),
                span,
            });
        }
        Ok(links.enter(index, depth))
    }

    pub(crate) fn leave_link(&mut self, Around(outer): Around) {
        self.sharing.links.around = outer;
    }
}
