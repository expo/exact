//! A component's members files (LLP 1091.002): each is loaded as a `use`d
//! file is, scoped through its own `use` lines with every member of the
//! component bound, and spliced into the component at its line.

use super::platform::{Line, Selected};
use super::{name_error, Loader};
use crate::platform_files::{platform_words, PlatformMembers, Version};
use crate::resolve::{resolve_reading_in, Origin, ResolveInputs, Resolved};
use crate::{CompileError, RelatedLocation};
use contract_syntax::members::{declared, splice_line, MembersLine};
use contract_syntax::{Component, File, Span};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// A `members` line and the file it loaded.
#[derive(Clone, Copy)]
pub(super) struct Part {
    /// The listing component, by its index in its file.
    pub(super) component: usize,
    /// The line, by its index among the component's.
    line: usize,
    /// The members file's unit.
    pub(super) unit: usize,
}

impl super::Unit {
    /// The units this one loads: its `use` lines' and its `members` lines'.
    pub(super) fn loads(&self) -> impl Iterator<Item = usize> + '_ {
        let parts = self.parts.iter().map(|p| p.unit);
        self.targets.iter().copied().chain(parts)
    }
}

impl Loader<'_, '_> {
    /// Load the file each `members` line of unit `index` names (D1).
    pub(super) fn link_members(
        &mut self,
        path: &Path,
        index: usize,
    ) -> Result<(), Vec<CompileError>> {
        let components = &self.units[index].file.components;
        let lines: Vec<(usize, usize, MembersLine)> = components
            .iter()
            .enumerate()
            .flat_map(|(c, component)| {
                let lines = component.members.lines.iter().enumerate();
                lines.map(move |(l, line)| (c, l, line.clone()))
            })
            .collect();
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let from = self.sources.origins[index].clone();
        for line in lines {
            let depth = self.active.len();
            let linked = self.link_part(&dir, &from, index, line);
            self.kept(depth, linked)?;
        }
        Ok(())
    }

    /// Load the file a `members` line of unit `index` names: the listing
    /// component's index, the line's index among its, and the line.
    fn link_part(
        &mut self,
        dir: &Path,
        from: &Origin,
        index: usize,
        (component, line, written): (usize, usize, MembersLine),
    ) -> Result<(), Vec<CompileError>> {
        let named = Line::of_members(&written);
        let (described, span) = (named.described.clone(), named.span);
        let relative = written.path.starts_with("./") || written.path.starts_with("../");
        if !relative || !written.path.ends_with(".contract") {
            let message = format!(
                "{described}: a members file is a `.contract` file named by a relative path, \
                 `./` or `../`"
            );
            return Err(vec![name_error("contract-use-path", message, span)]);
        }
        let Selected {
            resolved,
            specifier,
            interface,
        } = self.select(named, dir, from)?;
        let named = interface.as_ref().unwrap_or(&resolved).key.clone();
        let step = crate::module_targets::PackageStep::source(&specifier);
        let unit = self.load_resolved(resolved, step, &described, span)?;
        let part = Part {
            component,
            line,
            unit,
        };
        self.units[index].parts.push(part);
        if written.by_platform {
            let line = PlatformMembers {
                host: (index, component),
                named,
                target: self.cx.page_target.clone(),
                read: self.shown(unit),
                others: self.versions(&written.path, dir, from, unit),
                declared: HashSet::new(),
                places: Vec::new(),
            };
            self.sources.platform_members.push(line);
        }
        match interface {
            Some(interface) => self.check_members(&written, unit, &interface),
            None => Ok(()),
        }
    }

    /// What each file that other targets read for the line that names `path` gives the component.
    /// They only word an error of this target, so they are no inputs of its program, and one that
    /// cannot be read is left out.
    fn versions(&mut self, path: &str, dir: &Path, from: &Origin, read: usize) -> Vec<Version> {
        let stem = path.strip_suffix(".contract").unwrap_or(path);
        let siblings = platform_words().map(|word| format!("{stem}.{word}.contract"));
        let mut versions = Vec::new();
        for spec in std::iter::once(path.to_owned()).chain(siblings) {
            let found = resolve_reading_in(
                ResolveInputs {
                    policy: self.cx.policy.as_mut(),
                    contract_overlays: Some(&self.cx.contract_overlays),
                },
                &spec,
                dir,
                from,
                self.app_root,
                &mut Vec::new(),
                self.declaration_files.boundary.is_some(),
                &mut None,
            );
            let Some(found) = found.ok().filter(|f| f.key != self.sources.paths[read]) else {
                continue;
            };
            let text = match self.cx.held_contract_text(&found.key) {
                Some(text) => Ok(text),
                None => found.read_in(self.cx.policy.as_mut(), self.app_root),
            };
            let file = text.ok().and_then(|text| {
                match contract_syntax::parse_source_partial_raw(&text, 0) {
                    Ok(file) => Some(file),
                    Err(partial) => partial.file.map(|file| *file),
                }
            });
            if let Some(block) = file.and_then(|file| file.members) {
                versions.push(Version {
                    shown: self.shown_path(&found.key),
                    members: declared(&block).map(|(n, ..)| n.to_owned()).collect(),
                    provides: block.provides.iter().map(|b| b.name.clone()).collect(),
                });
            }
        }
        versions
    }

    /// Refuse a member that the target's file, `unit`, and the file that `line` names declare so
    /// differently that the component cannot use both alike: as an action and as a value, or as
    /// actions with other parameters.
    fn check_members(
        &mut self,
        line: &MembersLine,
        unit: usize,
        interface: &Resolved,
    ) -> Result<(), Vec<CompileError>> {
        // A file that did not parse whole already has its refusals.
        if !self.refused.errors.is_empty() {
            return Ok(());
        }
        let expected = self.parse_interface(&Line::of_members(line), interface)?;
        let (Some(want), Some(have)) = (&expected.members, &self.units[unit].file.members) else {
            return Ok(());
        };
        let shown = self.shown(unit);
        let wanted: HashMap<_, _> = (declared(want))
            .map(|(name, _, span)| (name, (member(want, name), span)))
            .collect();
        let mut errors = Vec::new();
        for (name, _, span) in declared(have) {
            let have = member(have, name);
            let Some((want, at)) = wanted.get(name).filter(|(want, _)| *want != have) else {
                continue;
            };
            let message = format!(
                "`{shown}` declares {have}, and `{}` declares {want}: declare it alike in both files, or rename one",
                line.path
            );
            let mut error = name_error("contract-members-interface", message, span);
            error.related = Box::new([RelatedLocation {
                span: *at,
                file: Some(interface.key.clone()),
                note: format!("the `{name}` that other targets read"),
            }]);
            errors.push(error);
        }
        match errors.is_empty() {
            true => Ok(()),
            false => Err(errors),
        }
    }

    /// Every component's members files, by the listing unit and component.
    fn hosts(&self) -> BTreeMap<(usize, usize), Vec<Part>> {
        let mut hosts: BTreeMap<(usize, usize), Vec<Part>> = BTreeMap::new();
        for (index, unit) in self.units.iter().enumerate() {
            for part in &unit.parts {
                hosts
                    .entry((index, part.component))
                    .or_default()
                    .push(*part);
            }
        }
        hosts
    }

    /// Refuse a members file its line's component does not own (D2), and a
    /// member declared in two of a component's files (D5); then give each
    /// file of a component the members its other files declare, so scoping
    /// binds them.
    pub(super) fn prepare_members(&mut self) -> Result<(), Vec<CompileError>> {
        let mut errors = Vec::new();
        let mut listed: HashMap<usize, Span> = HashMap::new();
        for ((host, component), parts) in self.hosts() {
            let owner = &self.units[host].file.components[component];
            for part in parts {
                let span = owner.members.lines[part.line].span;
                let shown = self.shown(part.unit);
                if let Some(first) = listed.insert(part.unit, span) {
                    let message = format!(
                        "{shown} is already listed by the `members` line on line {} of {}: a \
                         members file belongs to one component, listed once",
                        first.line,
                        self.shown(first.source_id as usize)
                    );
                    errors.push(name_error("contract-members-twice", message, span));
                    continue;
                }
                let name = &owner.name;
                match &self.units[part.unit].file.members {
                    Some(block) if block.name == *name => {}
                    Some(block) => {
                        let message = format!(
                            "{shown} holds members of `{}`, but `{name}` lists it: its block is \
                             `members {name}`",
                            block.name
                        );
                        errors.push(name_error("contract-members-owner", message, block.span));
                    }
                    None => {
                        let message = format!(
                            "{shown} has no `members {name}` block: a members file declares \
                             the component's members under one"
                        );
                        errors.push(name_error("contract-members-owner", message, span));
                    }
                }
            }
        }
        for (index, unit) in self.units.iter().enumerate() {
            if let Some(block) = &unit.file.members {
                if !listed.contains_key(&index) {
                    let lines = &self.sources.platform_members;
                    let replaced = lines.iter().find(|l| l.named == self.sources.paths[index]);
                    let message = match replaced {
                        Some(line) => format!(
                            "a `use` line reads this file, and the `members` line of `{}` reads \
                             `{}` in its place: end the `use` line with `by platform` too",
                            block.name, line.read
                        ),
                        None => format!(
                            "no `members \"…\"` line in `{}` lists this file, so its members \
                             belong to no component: list it in the component's body",
                            block.name
                        ),
                    };
                    errors.push(name_error("contract-members-unlisted", message, block.span));
                }
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        for ((host, component), parts) in self.hosts() {
            self.share_members(host, component, &parts)
                .map_err(|e| vec![e])?;
            self.place_platform_members((host, component), &parts);
        }
        Ok(())
    }

    /// Tell each `members … by platform` line of the component what it has on this target and where
    /// its parts are.
    fn place_platform_members(&mut self, host: (usize, usize), parts: &[Part]) {
        let mut lines = self.sources.platform_members.iter_mut();
        if !lines.any(|line| line.host == host) {
            return;
        }
        let file = &self.units[host.0].file;
        let own = &file.components[host.1];
        let first = own.span.line;
        let below = file.components.iter().map(|c| c.span.line);
        let end = below.filter(|line| *line > first).min();
        let mut places = vec![(host.0 as u32, first, end.unwrap_or(u32::MAX))];
        let mut names: HashSet<String> = HashSet::new();
        names.extend(declared(own).map(|(name, ..)| name.to_owned()));
        for part in parts {
            places.push((part.unit as u32, 0, u32::MAX));
            if let Some(block) = &self.units[part.unit].file.members {
                names.extend(declared(block).map(|(name, ..)| name.to_owned()));
            }
        }
        for line in &mut self.sources.platform_members {
            if line.host == host {
                line.declared.clone_from(&names);
                line.places.clone_from(&places);
            }
        }
    }

    /// Give a component and each of its members blocks the names the others
    /// declare, refusing one declared in two of its files.
    fn share_members(
        &mut self,
        host: usize,
        component: usize,
        parts: &[Part],
    ) -> Result<(), CompileError> {
        let own = &self.units[host].file.components[component];
        let blocks = parts.iter().map(|part| {
            self.units[part.unit]
                .file
                .members
                .as_ref()
                .expect("prepare_members checked every block")
        });
        // A bare `provide` reads a member of the same name. Check the two
        // namespaces separately and share only the members with other files.
        let mut first = HashMap::new();
        let mut record = |name, span: Span, provided| {
            let prior = *first.entry((name, provided)).or_insert(span);
            // The parser and type checker handle duplicates within a file.
            if prior.source_id == span.source_id {
                return Ok(());
            }
            let kind = if provided { "provided" } else { "declared" };
            let message = format!(
                "`{name}` is {kind} in {} and in {}. Rename one of the two bindings",
                self.shown(prior.source_id as usize),
                self.shown(span.source_id as usize)
            );
            let mut error = name_error("contract-members-duplicate", message, span);
            error.related = Box::new([RelatedLocation {
                span: prior,
                file: None,
                note: format!("`{name}` is first {kind} here"),
            }]);
            Err(error)
        };
        let mut files = Vec::new();
        for c in std::iter::once(own).chain(blocks) {
            let mut members = Vec::new();
            for (name, callable, span) in declared(c) {
                record(name, span, false)?;
                members.push((name, callable));
            }
            for binding in &c.provides {
                record(&binding.name, binding.span, true)?;
            }
            files.push(members);
        }
        let props: Vec<_> = own
            .props
            .iter()
            .chain(&own.injects)
            .map(|p| p.name.clone())
            .collect();
        let names = |skip: usize| -> Vec<(String, bool)> {
            files
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != skip)
                .flat_map(|(_, names)| names)
                .filter(|(name, _)| !props.iter().any(|prop| prop == name))
                .map(|&(name, callable)| (name.to_owned(), callable))
                .collect()
        };
        let outer = names(0);
        let blocks: Vec<_> = (1..=parts.len()).map(names).collect();
        self.units[host].file.components[component].members.outer = outer;
        for (part, outer) in parts.iter().zip(blocks) {
            let [listing, unit] = self
                .units
                .get_disjoint_mut([host, part.unit])
                .expect("a component cannot list its own file");
            let block = unit.file.members.as_mut().expect("checked");
            block.bind_collectors(Some(&listing.file.components[component]));
            let members = &mut block.members;
            members.props = props.clone();
            members.outer = outer;
        }
        Ok(())
    }

    /// For each unit that is a members file, the unit of the file that
    /// lists it. A declaration in that listing file and a binding in its
    /// members file are in one file once the members are pasted in (D4).
    pub(super) fn listed_by(&self) -> Vec<Option<usize>> {
        let mut listed = vec![None; self.units.len()];
        for (host, unit) in self.units.iter().enumerate() {
            for part in &unit.parts {
                listed[part.unit] = Some(host);
            }
        }
        listed
    }

    /// Each file's local bindings outside its members block, and those in
    /// its block, which join the listing file's once pasted in. Neither counts
    /// the names `prepare_members` copied across from the component's other
    /// files: each is bound where it is declared.
    pub(super) fn bindings_by_file_from<'a>(
        &self,
        summaries: &'a [contract_syntax::scope::FileRefSummary],
    ) -> (Vec<&'a HashSet<String>>, Vec<&'a HashSet<String>>) {
        let own = summaries.iter().map(|s| &s.bound).collect();
        let blocks = summaries.iter().map(|s| &s.members_bound).collect();
        (own, blocks)
    }

    /// Splice every members block, scoped, into its component at its line
    /// (D4): last line first, so each line's place among the component's own
    /// members holds. Then decide the refusals the parser left to the whole
    /// component, kept with the syntax refusals so the rest is still checked.
    pub(super) fn splice_members(&mut self) {
        let hosts = self.hosts();
        for (&(host, component), parts) in &hosts {
            let mut parts = parts.clone();
            parts.sort_by_key(|p| std::cmp::Reverse(p.line));
            for part in parts {
                let block = self.units[part.unit].file.members.take();
                let block = block.expect("prepare_members checked every block");
                let name = self.units[part.unit].file.names.name(block.span);
                let c = &mut self.units[host].file.components[component];
                self.sources.member_owners.push((name, c.name.clone()));
                splice_line(c, part.line, block);
            }
        }
        // Decide each deferred refusal with the actions from every file of a
        // component: a call in a block, its component's; any other call in a
        // file that lists members files, those of that file's components,
        // each after the splice. The parser has already counted the
        // declarations of the file the call is written in.
        let names = |c: &contract_syntax::Component| -> HashSet<String> {
            c.actions.iter().map(|a| a.name.clone()).collect()
        };
        let mut component_of = HashMap::new();
        for (&(host, component), parts) in &hosts {
            let actions = names(&self.units[host].file.components[component]);
            for part in parts {
                component_of.insert(part.unit, actions.clone());
            }
        }
        for index in 0..self.units.len() {
            let deferred = std::mem::take(&mut self.units[index].file.deferred);
            if deferred.is_empty() {
                continue;
            }
            let file = &self.units[index].file;
            let own: HashSet<String> = file.components.iter().flat_map(names).collect();
            let none = HashSet::new();
            for d in deferred {
                // A block's call counts its component's actions and, as any
                // call in its file, those of the file's own components.
                let component = match d.in_block {
                    true => component_of.get(&index).unwrap_or(&none),
                    false => &none,
                };
                let action = own.contains(&d.name) || component.contains(&d.name);
                if action == d.if_action {
                    let error = self.sources.resolve(CompileError::from(d.error));
                    self.refused.errors.push(error);
                }
            }
        }
    }
}

/// How the other files of a component use its member `name`, as written.
fn member(c: &Component, name: &str) -> String {
    let Some(action) = c.actions.iter().find(|a| a.name == name) else {
        return format!("the value `{name}`");
    };
    let types = action.params.iter().map(|p| match &p.ty {
        Some(ty) => ty.to_string(),
        None => p.name.clone(),
    });
    let types: Vec<_> = types.collect();
    format!("the action `{name}({})`", types.join(", "))
}

/// Refuse a members line or block in a source text compiled with no path
/// (`compile`): it has no file to read members from, and its members would
/// otherwise be dropped unread.
pub(crate) fn standalone_members(file: &File) -> Result<(), CompileError> {
    let lines = file.components.iter().flat_map(|c| &c.members.lines);
    if let Some(line) = lines.into_iter().next() {
        let message = format!(
            "`members \"{}\"` needs this file's own path to resolve: compile it with \
             `contract build <file>` (`compile_path`)",
            line.path
        );
        return Err(name_error("contract-use-unresolved", message, line.span));
    }
    if let Some(block) = &file.members {
        let message = format!(
            "no `members \"…\"` line in `{}` lists this text, so its members belong to no \
             component: compile the component's file by its path",
            block.name
        );
        return Err(name_error("contract-members-unlisted", message, block.span));
    }
    Ok(())
}
