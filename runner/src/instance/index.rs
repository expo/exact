//! Immutable plan indexing and each runner's evaluated binding values.
use super::*;

type SiteParent = (Option<NodesId>, Option<ArmsId>);

/// Child sites shared by runners of one immutable plan; evaluated values stay local.
#[derive(Debug)]
pub struct SiteIndex {
    pub(crate) data: std::sync::Arc<SiteData>,
    pub(super) keyframes: bridge::KeyframesTable,
    pub(super) resolve_keyframes: bridge::KeyframesLink,
    /// Values may contain runner-owned references; only indexing is shared.
    pub(super) constants: RefCell<BTreeMap<u32, Value>>,
}

#[derive(Debug)]
pub(crate) struct SiteData {
    groups: Vec<(SiteParent, std::ops::Range<usize>)>,
    sites: Vec<(u32, Site)>,
    pub(super) contains_regions: Vec<bool>,
    pub(super) may_be_list: Vec<bool>,
    pub(super) contains_collections: Vec<bool>,
    pub(super) region_contains_collections: Vec<bool>,
    pub(super) deps: Deps,
    pub(super) projections: Vec<vm::Prepared>,
    /// Per node: style rows that have more than one binding on the node.
    pub(super) layered_styles: Vec<exact_kernel::StyleMask>,
    /// Per binding: dense index in `NodeInst::last`, or `u32::MAX` if constant.
    pub(super) binding_slots: Vec<u32>,
    /// Non-constant local binding indices per node, concatenated.
    pub(super) dynamic_bindings: Vec<u32>,
    /// Range in `dynamic_bindings` for each node.
    pub(super) node_dynamic: Vec<std::ops::Range<usize>>,
    /// Per binding: if `!= u32::MAX`, local index on the same node of an
    /// earlier non-opaque binding with identical bytecode whose evaluated
    /// value can be reused within the same `emit_bindings` pass.
    pub(super) binding_dup_of: Vec<u32>,
    /// Per binding: `true` if a later binding on the same node reuses this
    /// binding's evaluated value.
    pub(super) binding_dup_source: Vec<bool>,
    /// Per binding: `true` when this is a `TranslatePercent` or `TranslateZ`
    /// row whose `binding_dup_of` source is this node's `Translate` row.
    pub(super) binding_dup_translate: Vec<bool>,
    /// The type and family tokens that vary by an app axis, sorted.
    varying_type: Vec<Box<str>>,
}

impl SiteIndex {
    /// Index the exact parent/arm pair, preserving authored order and rank
    /// ties, with every capability linked.
    pub fn new(plan: &Plan) -> Self {
        Self::linked(plan, crate::RunnerLinks::ALL.keyframes)
    }

    /// [`SiteIndex::new`], resolving keyframes as `keyframes` links.
    pub fn linked(plan: &Plan, keyframes: bridge::KeyframesLink) -> Self {
        let mut entries = Vec::with_capacity(plan.nodes.len() + plan.regions.len());
        for (i, n) in plan.nodes.iter().enumerate() {
            entries.push(((n.parent, n.arm), n.order, Site::Node(NodesId(i as u32))));
        }
        for (i, r) in plan.regions.iter().enumerate() {
            entries.push((
                (r.parent, r.arm),
                r.order,
                Site::Region(RegionsId(i as u32)),
            ));
        }
        let key = |i: usize| (entries[i].0, entries[i].1, entries[i].2.rank());
        let order = stable_order(entries.len(), &|i, j| key(i) < key(j));
        let mut groups: Vec<(SiteParent, std::ops::Range<usize>)> = Vec::new();
        let mut sites = Vec::with_capacity(entries.len());
        for (parent, order, site) in order.into_iter().map(|i| entries[i]) {
            let end = sites.len() + 1;
            if let Some((previous, range)) = groups
                .last_mut()
                .filter(|(previous, _)| *previous == parent)
            {
                debug_assert_eq!(*previous, parent);
                range.end = end;
            } else {
                groups.push((parent, sites.len()..end));
            }
            sites.push((order, site));
        }
        groups.shrink_to_fit();
        // Only a region can hold instance storage. Mark the plain nodes whose
        // children the owner walk may need, including nodes not realized yet.
        let mut contains_regions = vec![false; plan.nodes.len()];
        for region in &plan.regions {
            let mut parent = region.parent;
            while let Some(node) = parent {
                let marked = &mut contains_regions[node.0 as usize];
                if *marked {
                    break;
                }
                *marked = true;
                parent = plan.node(node).parent;
            }
        }
        let mut may_be_list = vec![false; plan.nodes.len()];
        let mut contains_collections = vec![false; plan.nodes.len()];
        let mut region_contains_collections = vec![false; plan.regions.len()];
        let mut list_work: Vec<Site> = Vec::new();
        for (i, n) in plan.nodes.iter().enumerate() {
            let mut has_virtualized = false;
            for b in n.bindings.iter() {
                let b = plan.binding(b);
                if b.kind == BindingKind::Prop {
                    if b.id == exact_kernel::PropId::Virtualized as u16 {
                        may_be_list[i] = true;
                        has_virtualized = true;
                    } else if matches!(
                        b.id,
                        id if id == exact_kernel::PropId::ReachMargin as u16
                            || id == exact_kernel::PropId::InitialItemCount as u16
                            || id == exact_kernel::PropId::ScrollFollowEnd as u16
                            || id == exact_kernel::PropId::KeepMounted as u16
                            || id == exact_kernel::PropId::ScrollStart as u16
                            || id == exact_kernel::PropId::EstimatedItemHeight as u16
                            || id == exact_kernel::PropId::EstimatedItemWidth as u16
                    ) {
                        may_be_list[i] = true;
                    }
                }
            }
            if has_virtualized {
                list_work.push(Site::Node(NodesId(i as u32)));
            }
        }
        while let Some(site) = list_work.pop() {
            let (parent, arm) = match site {
                Site::Node(n) => {
                    let row = plan.node(n);
                    (row.parent, row.arm)
                }
                Site::Region(r) => {
                    let row = plan.region(r);
                    (row.parent, row.arm)
                }
            };
            if let Some(p) = parent {
                if !contains_collections[p.0 as usize] {
                    contains_collections[p.0 as usize] = true;
                    list_work.push(Site::Node(p));
                }
            }
            if let Some(a) = arm {
                let r = plan.arm(a).region;
                if !region_contains_collections[r.0 as usize] {
                    region_contains_collections[r.0 as usize] = true;
                    list_work.push(Site::Region(r));
                }
            }
        }
        use exact_kernel::style::theme::Kind;
        let mut varying_type: Vec<Box<str>> = plan
            .theme
            .iter()
            .filter(|r| {
                matches!(Kind::of(r.kind), Some(Kind::Type | Kind::Family)) && r.slices.len > 0
            })
            .map(|r| plan.str(r.name).into())
            .collect();
        varying_type.sort_unstable();
        let mut index = Self {
            data: std::sync::Arc::new(SiteData {
                groups,
                sites,
                contains_regions,
                may_be_list,
                contains_collections,
                region_contains_collections,
                deps: Deps::default(),
                projections: plan
                    .bindings
                    .iter()
                    .map(|b| vm::Prepared::new(plan.code(b.expr)))
                    .collect(),
                layered_styles: Vec::new(),
                binding_slots: Vec::new(),
                dynamic_bindings: Vec::new(),
                node_dynamic: Vec::new(),
                binding_dup_of: Vec::new(),
                binding_dup_source: Vec::new(),
                binding_dup_translate: Vec::new(),
                varying_type,
            }),
            keyframes: bridge::keyframes(plan),
            resolve_keyframes: keyframes,
            constants: RefCell::default(),
        };
        let deps = Deps::new(plan, &index);
        let mut layered_styles = Vec::with_capacity(plan.nodes.len());
        let mut binding_slots = vec![u32::MAX; plan.bindings.len()];
        let mut dynamic_bindings = Vec::new();
        let mut node_dynamic = Vec::with_capacity(plan.nodes.len());
        let mut binding_dup_of = vec![u32::MAX; plan.bindings.len()];
        let mut binding_dup_source = vec![false; plan.bindings.len()];
        let mut binding_dup_translate = vec![false; plan.bindings.len()];
        for row in plan.nodes.iter() {
            let mut seen = exact_kernel::StyleMask::default();
            let mut layered = exact_kernel::StyleMask::default();
            let mut slot = 0u32;
            let dyn_start = dynamic_bindings.len();
            let len = row.bindings.len as usize;
            for i in 0..len {
                let bi = (row.bindings.start + i as u32) as usize;
                let b = plan.binding(exact_plan::BindingsId(bi as u32));
                let is_mode =
                    b.kind == BindingKind::Style && b.id == exact_kernel::StyleId::Mode as u16;
                if b.kind == BindingKind::Style {
                    if let Some(style) = exact_kernel::StyleId::from_bit(b.id as u32) {
                        if seen.has(style) {
                            layered.set(style);
                        } else {
                            seen.set(style);
                        }
                    }
                }
                let reads = &deps.bindings[bi];
                if !reads.is_constant() {
                    binding_slots[bi] = slot;
                    slot += 1;
                    dynamic_bindings.push(i as u32);
                    if b.kind == BindingKind::Style && !reads.opaque && !is_mode {
                        let code_i = plan.code(b.expr);
                        for j in 0..i {
                            let bj = (row.bindings.start + j as u32) as usize;
                            let prev = plan.binding(exact_plan::BindingsId(bj as u32));
                            let prev_mode = prev.kind == BindingKind::Style
                                && prev.id == exact_kernel::StyleId::Mode as u16;
                            if prev.kind == BindingKind::Style
                                && !prev_mode
                                && plan.code(prev.expr) == code_i
                            {
                                binding_dup_of[bi] = j as u32;
                                binding_dup_source[bj] = true;
                                if prev.id == exact_kernel::StyleId::Translate as u16
                                    && (b.id == exact_kernel::StyleId::TranslatePercent as u16
                                        || b.id == exact_kernel::StyleId::TranslateZ as u16)
                                {
                                    binding_dup_translate[bi] = true;
                                }
                                break;
                            }
                        }
                    }
                }
            }
            layered_styles.push(layered);
            node_dynamic.push(dyn_start..dynamic_bindings.len());
        }
        let data = std::sync::Arc::get_mut(&mut index.data).unwrap();
        data.deps = deps;
        data.layered_styles = layered_styles;
        data.binding_slots = binding_slots;
        data.dynamic_bindings = dynamic_bindings;
        data.node_dynamic = node_dynamic;
        data.binding_dup_of = binding_dup_of;
        data.binding_dup_source = binding_dup_source;
        data.binding_dup_translate = binding_dup_translate;
        index
    }

    pub(crate) fn sharing(
        plan: &Plan,
        data: std::sync::Arc<SiteData>,
        keyframes: bridge::KeyframesLink,
    ) -> Self {
        Self {
            data,
            keyframes: bridge::keyframes(plan),
            resolve_keyframes: keyframes,
            constants: RefCell::default(),
        }
    }

    /// What every binding, site, derive and resource argument reads.
    pub(crate) fn deps(&self) -> &Deps {
        &self.data.deps
    }

    /// What a region's row body reads outside its own item and position.
    pub fn row_dependencies(&self, region: RegionsId) -> RowDependencies {
        self.data.deps.row_dependencies(region.0 as usize)
    }

    /// Whether `name` is a type or family token that varies by an app axis.
    pub(super) fn varying_type(&self, name: &str) -> bool {
        (self.data.varying_type)
            .binary_search_by(|n| (**n).cmp(name))
            .is_ok()
    }

    /// Whether site `node` has child sites: nodes, or regions, in any arm.
    pub(super) fn has_children(&self, node: NodesId) -> bool {
        let groups = &self.data.groups;
        let at = groups.partition_point(|((parent, _), _)| *parent < Some(node));
        groups
            .get(at)
            .is_some_and(|((parent, _), _)| *parent == Some(node))
    }

    pub(super) fn children(&self, parent: Option<NodesId>, arm: Option<ArmsId>) -> &[(u32, Site)] {
        self.data
            .groups
            .binary_search_by_key(&(parent, arm), |(key, _)| *key)
            .map_or(&[], |i| &self.data.sites[self.data.groups[i].1.clone()])
    }
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
