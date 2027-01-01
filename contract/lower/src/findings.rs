//! What a lowering reports of the checked view: refusals of the view and its files, and warnings.
//!
//! Equal calls of a large page share their nodes in that view, and a finding at one of them can
//! be needed at the others too ([`Shared::standing`]). The calls around it are then expanded
//! apart and the view is read again. What the check, the analysis and the lowering established
//! stays.

use crate::warnings::{self, described, TextStyles};
use crate::{bundled, cx::LowerCx, LowerError, Sites};
use contract_syntax::{inline::Shared, progress, Span};
use contract_types::Checked;
use exact_plan::Plan;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// How often to expand more calls apart. A view read again can have a finding that the one before
/// had nowhere.
const ROUNDS: usize = 3;

/// The refusals and the warnings of the files that a view names.
pub(crate) type Assets = (Vec<LowerError>, Vec<LowerError>);

#[derive(Default)]
pub(crate) struct Findings {
    pub(crate) assets: Vec<LowerError>,
    pub(crate) view: Vec<LowerError>,
    pub(crate) warnings: Vec<LowerError>,
    /// The calls that include each element that has no name.
    pub(crate) calls: BTreeMap<(Span, String), Vec<Span>>,
}

impl Findings {
    /// The spans that stand for others in `shared` at which something was found.
    pub(crate) fn standing(&self, shared: &Shared) -> BTreeSet<Span> {
        let all = self.assets.iter().chain(&self.view).chain(&self.warnings);
        all.flat_map(|e| shared.standing(e.span, &e.message))
            .collect()
    }
}

/// What the findings read beside the view.
pub(crate) struct Reading<'l> {
    pub(crate) cx: &'l LowerCx,
    pub(crate) result: &'l Result<(Plan, Option<Sites>), Vec<LowerError>>,
    pub(crate) text_styles: &'l TextStyles,
    /// The `var()` fallbacks that are not read, if the caller takes warnings.
    pub(crate) warns: Option<&'l [(Span, String)]>,
    /// The app's files, if they are checked.
    pub(crate) assets: Option<(&'l Path, bool)>,
    pub(crate) callers: bool,
}

impl Reading<'_> {
    /// The findings in the view of `checked`, where `assets` are those of its files.
    pub(crate) fn of(&self, checked: &Checked<'_>, (assets, mut extra): Assets) -> Findings {
        let Self { cx, result, .. } = self;
        let (mut view, found) = warnings::refusals_view(checked.file, &checked.expanded, cx);
        let found = found.into_iter().filter(|(error, _)| {
            error.id != described::DIALOG
                || result.is_ok() && !cx.titled_alerts.contains(&error.span)
        });
        let (described, calls): (Vec<_>, _) = found
            .map(|(error, calls)| (error.clone(), ((error.span, error.message), calls)))
            .unzip();
        if described::refuses(cx.shortcut_platform) {
            view.extend(described);
        } else {
            extra.extend(described);
        }
        let mut warnings = Vec::new();
        if let Some(fallbacks) = self.warns {
            extra.extend(crate::var_tokens::fallback_warning(fallbacks));
            warnings = warnings::with_text_styles(cx, checked, self.text_styles, extra);
            crate::termination::append_warnings(result, checked, &mut warnings);
        }
        Findings {
            assets,
            view,
            warnings,
            calls,
        }
    }

    /// The findings of a view where those in `found` stand for themselves, and what its places
    /// share. `found` is from the view of `checked`, which is not read again.
    pub(crate) fn apart(
        &self,
        checked: &Checked<'_>,
        mut found: Findings,
        mut shared: Shared,
    ) -> (Findings, Shared) {
        let mut apart = BTreeSet::new();
        for _ in 0..ROUNDS {
            let at = found.standing(&shared);
            if at.is_empty() {
                break;
            }
            apart.extend(shared.alike(at));
            let Some(view) = self.view_apart(checked, &apart) else {
                break;
            };
            let assets = self.assets.map(|(root, native)| {
                bundled::check(crate::repeats::held(&view.expanded), root, native, None)
            });
            found = self.of(&view, assets.unwrap_or_default());
            shared = view.expanded.shared_calls().clone();
        }
        (found, shared)
    }

    /// `checked` with the calls apart that differ at the spans `at`.
    fn view_apart<'a>(&self, checked: &Checked<'a>, at: &BTreeSet<Span>) -> Option<Checked<'a>> {
        let phase = progress::phase("apart", || [("spans", at.len())]);
        let full = &checked.expanded;
        let mut file = checked.file.clone();
        file.names.vnext_mut().calls_apart_at.clone_from(at);
        let (mut expanded, errors) = contract_syntax::inline::expand_checked_selective(
            &file,
            self.callers,
            &full.unexpanded,
            true,
        );
        phase.end(|| expanded.counts());
        if file.excess().is_some() || !errors.is_empty() {
            return None;
        }
        contract_syntax::hygiene(&mut expanded, &file);
        let types = Cow::Borrowed(&checked.types);
        let types = crate::components_frames::project(full, types, &expanded, None).ok()?;
        let mut view = Checked {
            file: checked.file,
            types: types.into_owned(),
            expanded,
        };
        crate::entry::rewrite(&mut view).ok()?;
        Some(view)
    }
}
