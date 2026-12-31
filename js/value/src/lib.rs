//! Values across the seam as JSON, directed by the plan's declared shapes
//! (LLP 1027 D2): records are objects keyed by their declared field names,
//! lists are arrays, `option` is `null` or the value, numbers are finite.
//! The plan's `sources` table says which shape each argument and each answer
//! has; the conversion never guesses.

use exact_plan::{Plan, TypeKind, TypesId, Value};
use exact_sort::SmallSort;
use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

pub mod declared;
mod decode;
pub mod json;
pub mod mended;
mod parse;
#[cfg(exact_skipped_lists)]
pub mod skipped;
pub mod slab;
pub use decode::{
    from_json_text, reply_from_json_slice, reply_from_json_text, reply_reusing, Reply, Rows,
};

/// The encoded answer and, for a collection number, its exact decimal spelling.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(exact_field_defaults)]
pub struct DefaultValue {
    bytes: Vec<u8>,
    number: Option<Box<str>>,
}

/// A record's declared fields, shared across repeated plan references.
#[derive(Debug, Clone)]
pub struct RecordFields(Arc<Record>);

#[derive(Debug)]
struct Record {
    fields: Box<[(String, Shape)]>,
    order: OnceLock<Option<Box<[usize]>>>,
}

impl RecordFields {
    /// Wrap declared fields for sharing across `Shape` references.
    pub fn new(fields: impl Into<Vec<(String, Shape)>>) -> Self {
        Self(Arc::new(Record {
            fields: fields.into().into_boxed_slice(),
            order: OnceLock::new(),
        }))
    }

    // None means a name repeats. Short records need no index.
    fn name_order(&self) -> Option<&[usize]> {
        self.0
            .order
            .get_or_init(|| {
                if self.len() <= 32 {
                    let repeated = self
                        .iter()
                        .enumerate()
                        .any(|(i, (name, _))| self[..i].iter().any(|(other, _)| name == other));
                    return (!repeated).then(Box::default);
                }
                let mut order: Vec<_> = (0..self.len()).collect();
                order.small_sort_by_key(|&i| &self[i].0);
                if order.windows(2).any(|p| self[p[0]].0 == self[p[1]].0) {
                    return None;
                }
                Some(order.into_boxed_slice())
            })
            .as_deref()
    }

    /// Address of the shared field slice backing this record shape.
    pub fn as_ptr(&self) -> *const (String, Shape) {
        self.0.fields.as_ptr()
    }
}

impl PartialEq for RecordFields {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        let mut seen = HashSet::new();
        fields_eq(self, other, &mut seen)
    }
}

fn shape_eq(a: &Shape, b: &Shape, seen: &mut HashSet<(usize, usize)>) -> bool {
    match (a, b) {
        (Shape::Number, Shape::Number)
        | (Shape::Bool, Shape::Bool)
        | (Shape::String, Shape::String)
        | (Shape::Unit, Shape::Unit) => true,
        (Shape::Option(x), Shape::Option(y)) | (Shape::List(x), Shape::List(y)) => {
            if Arc::ptr_eq(x, y) {
                return true;
            }
            let pair = (Arc::as_ptr(x) as usize, Arc::as_ptr(y) as usize);
            if seen.contains(&pair) {
                return true;
            }
            let eq = shape_eq(x, y, seen);
            if eq {
                seen.insert(pair);
            }
            eq
        }
        (Shape::Record(x), Shape::Record(y)) => {
            if Arc::ptr_eq(&x.0, &y.0) {
                return true;
            }
            let pair = (x.as_ptr() as usize, y.as_ptr() as usize);
            if seen.contains(&pair) {
                return true;
            }
            let eq = fields_eq(x, y, seen);
            if eq {
                seen.insert(pair);
            }
            eq
        }
        #[cfg(exact_field_defaults)]
        (Shape::Default(x, dx), Shape::Default(y, dy)) => dx == dy && shape_eq(x, y, seen),
        #[cfg(exact_skipped_lists)]
        (Shape::Skip(x, _), Shape::Skip(y, _)) => shape_eq(x, y, seen),
        #[cfg(exact_skipped_lists)]
        (Shape::OneOf(x), Shape::OneOf(y)) => x == y,
        #[cfg(exact_skipped_lists)]
        (Shape::AtMost(x, m), Shape::AtMost(y, n)) => m == n && shape_eq(x, y, seen),
        _ => false,
    }
}

fn fields_eq(
    a: &[(String, Shape)],
    b: &[(String, Shape)],
    seen: &mut HashSet<(usize, usize)>,
) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|((na, sa), (nb, sb))| na == nb && shape_eq(sa, sb, seen))
}

impl Deref for RecordFields {
    type Target = [(String, Shape)];

    fn deref(&self) -> &Self::Target {
        &self.0.fields
    }
}

impl AsRef<[(String, Shape)]> for RecordFields {
    fn as_ref(&self) -> &[(String, Shape)] {
        &self.0.fields
    }
}

impl<'a> IntoIterator for &'a RecordFields {
    type Item = &'a (String, Shape);
    type IntoIter = std::slice::Iter<'a, (String, Shape)>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl From<Vec<(String, Shape)>> for RecordFields {
    fn from(fields: Vec<(String, Shape)>) -> Self {
        Self::new(fields)
    }
}

/// A declared shape, owned: what one `TypesId` in a plan denotes.
///
/// Composite children are reference-counted so a plan's type DAG stays
/// proportional to its distinct type rows rather than expanding into an
/// exponential tree.
#[derive(Debug, Clone)]
pub enum Shape {
    /// `number`.
    Number,
    /// `bool`.
    Bool,
    /// `string`.
    String,
    /// `unit`.
    Unit,
    /// `option<T>`.
    Option(Arc<Shape>),
    /// `T[]`.
    List(Arc<Shape>),
    /// A record: named fields in declared order.
    Record(RecordFields),
    /// A record field with a declared literal default.
    #[cfg(exact_field_defaults)]
    Default(Arc<Shape>, Arc<DefaultValue>),
    /// An item that its list leaves out when it does not match (LLP 1016.005).
    #[cfg(exact_skipped_lists)]
    Skip(Arc<Shape>, Arc<skipped::Skipped>),
    /// A string of a declared enum. Only a plan with a marked list has it, because elsewhere
    /// the check of the whole answer finds a string outside the enum.
    #[cfg(exact_skipped_lists)]
    OneOf(Arc<[Box<str>]>),
    /// A list with a declared maximum. Only a plan with a marked list has it, because a list that
    /// left items out no longer shows how many it received.
    #[cfg(exact_skipped_lists)]
    AtMost(Arc<Shape>, u32),
}

impl PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Shape::Number, Shape::Number)
            | (Shape::Bool, Shape::Bool)
            | (Shape::String, Shape::String)
            | (Shape::Unit, Shape::Unit) => true,
            (Shape::Option(x), Shape::Option(y)) | (Shape::List(x), Shape::List(y)) => {
                if Arc::ptr_eq(x, y) {
                    return true;
                }
                let mut seen = HashSet::new();
                shape_eq(x, y, &mut seen)
            }
            (Shape::Record(x), Shape::Record(y)) => x == y,
            #[cfg(exact_field_defaults)]
            (Shape::Default(x, dx), Shape::Default(y, dy)) => dx == dy && x == y,
            #[cfg(exact_skipped_lists)]
            (Shape::Skip(x, _), Shape::Skip(y, _)) => x == y,
            #[cfg(exact_skipped_lists)]
            (Shape::OneOf(x), Shape::OneOf(y)) => x == y,
            #[cfg(exact_skipped_lists)]
            (Shape::AtMost(x, m), Shape::AtMost(y, n)) => m == n && x == y,
            _ => false,
        }
    }
}

const MAX_DEPTH: usize = 64;

/// Builds [`Shape`] values from one [`Plan`], memoizing each visited `TypesId`
/// so repeated references across fields, parameters and sources share one
/// allocation per plan type row.
pub struct PlanShapes<'a> {
    plan: &'a Plan,
    built: HashMap<TypesId, Arc<Shape>>,
    max_depth: HashMap<TypesId, usize>,
    visiting: Vec<TypesId>,
    constructions: usize,
    #[cfg(exact_skipped_lists)]
    answers: bool,
}

impl<'a> PlanShapes<'a> {
    /// Prepare a memoizing shape builder over `plan`.
    pub fn new(plan: &'a Plan) -> Self {
        Self {
            plan,
            built: HashMap::new(),
            max_depth: HashMap::new(),
            visiting: Vec::new(),
            constructions: 0,
            #[cfg(exact_skipped_lists)]
            answers: false,
        }
    }

    /// As [`Self::new`], for the answers of sources: a marked list leaves out the items that
    /// do not match (LLP 1016.005 D4).
    pub fn answers(plan: &'a Plan) -> Self {
        Self {
            #[cfg(exact_skipped_lists)]
            answers: plan.has_skipped_lists(),
            ..Self::new(plan)
        }
    }

    /// The shape `ty` denotes in the plan, sharing any already-built subshapes.
    pub fn shape(&mut self, ty: TypesId) -> Result<Shape, String> {
        let (shape, _) = self.build(ty, 0)?;
        Ok((*shape).clone())
    }

    /// The shape of a source's answer, which can be a marked list itself.
    pub fn answer(&mut self, row: &exact_plan::SourcesRow) -> Result<Shape, String> {
        let shape = self.shape(row.ty)?;
        #[cfg(exact_skipped_lists)]
        if self.answers && self.plan.skips_answer(row) {
            return Ok(shape.skipping(self.plan.str(row.name).into()));
        }
        Ok(shape)
    }

    /// How many distinct plan type rows were constructed by this builder.
    pub fn constructions(&self) -> usize {
        self.constructions
    }

    fn build(&mut self, ty: TypesId, depth: usize) -> Result<(Arc<Shape>, usize), String> {
        if depth > MAX_DEPTH {
            return Err("a shape nests deeper than 64".into());
        }
        if let Some(&sub_depth) = self.max_depth.get(&ty) {
            if depth + sub_depth > MAX_DEPTH {
                return Err("a shape nests deeper than 64".into());
            }
            return Ok((self.built[&ty].clone(), sub_depth));
        }
        if self.visiting.contains(&ty) {
            return Err("a shape nests deeper than 64".into());
        }
        let row = self
            .plan
            .types
            .get(ty.0 as usize)
            .ok_or_else(|| format!("no type row {}", ty.0))?;
        self.visiting.push(ty);
        let built = match row.kind {
            TypeKind::Number => Ok((Shape::Number, 0)),
            TypeKind::Bool => Ok((Shape::Bool, 0)),
            #[cfg(exact_skipped_lists)]
            TypeKind::String if self.answers && !row.fields.is_empty() => {
                let member = |id| self.plan.str(self.plan.field(id).name).into();
                Ok((Shape::OneOf(row.fields.iter().map(member).collect()), 0))
            }
            TypeKind::String => Ok((Shape::String, 0)),
            TypeKind::Unit => Ok((Shape::Unit, 0)),
            TypeKind::Option | TypeKind::List => {
                let elem_ty = row
                    .elem
                    .ok_or_else(|| "an option or list without an element type".to_string());
                elem_ty.and_then(|e| {
                    let (inner, child_depth) = self.build(e, depth + 1)?;
                    let shape = match row.kind {
                        TypeKind::Option => Shape::Option(inner),
                        _ => Shape::List(inner),
                    };
                    #[cfg(exact_skipped_lists)]
                    let shape = match self.plan.list_maximum(ty) {
                        Some(maximum) if self.answers => {
                            Shape::AtMost(Arc::new(shape), maximum.get())
                        }
                        _ => shape,
                    };
                    Ok((shape, child_depth + 1))
                })
            }
            TypeKind::Record => {
                let start = row.fields.start as usize;
                let end = start + row.fields.len as usize;
                let rows = self
                    .plan
                    .fields
                    .get(start..end)
                    .ok_or_else(|| "a record's fields run past the table".to_string());
                rows.and_then(|rows| {
                    let mut fields = Vec::with_capacity(rows.len());
                    let mut max_child_depth = 0usize;
                    for f in rows {
                        let (field_shape, child_depth) = self.build(f.ty, depth + 1)?;
                        max_child_depth = max_child_depth.max(child_depth + 1);
                        let name = self.plan.strings.get(f.name.0 as usize).ok_or_else(|| {
                            "a record's field name runs past the string table".to_string()
                        })?;
                        #[cfg(any(exact_field_defaults, exact_skipped_lists))]
                        let id = exact_plan::FieldsId((start + fields.len()) as u32);
                        #[cfg(exact_skipped_lists)]
                        let field_shape = if self.answers && self.plan.skips_field(id) {
                            let record = self.plan.str(row.name);
                            Arc::new(field_shape.skipping(format!("{record}.{name}")))
                        } else {
                            field_shape
                        };
                        #[cfg(exact_field_defaults)]
                        let shape = if let Some(default) = self.plan.default_for(id) {
                            let value = self
                                .plan
                                .default_value(default)
                                .ok_or_else(|| "invalid field default".to_string())?;
                            let number = (default.kind == TypeKind::Number)
                                .then(|| self.plan.str(default.literal).into());
                            Shape::Default(
                                field_shape,
                                Arc::new(DefaultValue {
                                    bytes: value.to_bytes(),
                                    number,
                                }),
                            )
                        } else {
                            (*field_shape).clone()
                        };
                        #[cfg(not(exact_field_defaults))]
                        let shape = (*field_shape).clone();
                        fields.push((name.to_string(), shape));
                    }
                    Ok((Shape::Record(RecordFields::from(fields)), max_child_depth))
                })
            }
        };
        self.visiting.pop();
        let (shape, sub_depth) = built?;
        let shared = Arc::new(shape);
        self.constructions += 1;
        self.built.insert(ty, shared.clone());
        self.max_depth.insert(ty, sub_depth);
        Ok((shared, sub_depth))
    }
}

impl Shape {
    /// The shape `ty` denotes in `plan`.
    pub fn from_plan(plan: &Plan, ty: TypesId) -> Result<Shape, String> {
        PlanShapes::new(plan).shape(ty)
    }

    /// Wrap an `option<T>` shape.
    pub fn option(inner: Shape) -> Shape {
        Shape::Option(Arc::new(inner))
    }

    /// Wrap a `T[]` shape.
    pub fn list(inner: Shape) -> Shape {
        Shape::List(Arc::new(inner))
    }

    /// Wrap a record shape from declared `(name, shape)` pairs.
    pub fn record(fields: impl Into<Vec<(String, Shape)>>) -> Shape {
        Shape::Record(RecordFields::new(fields))
    }

    /// The shape of a source's answer, which can be a marked list itself.
    pub fn answer(plan: &Plan, source: &exact_plan::SourcesRow) -> Result<Shape, String> {
        PlanShapes::answers(plan).answer(source)
    }

    /// Unwrap a field's default, a list's maximum and the mark of its item to the underlying shape.
    #[inline]
    pub fn without_default(&self) -> &Shape {
        #[cfg(exact_field_defaults)]
        if let Shape::Default(inner, _) = self {
            return inner.without_default();
        }
        #[cfg(exact_skipped_lists)]
        match self {
            Shape::Skip(inner, _) | Shape::AtMost(inner, _) => return inner.without_default(),
            Shape::OneOf(_) => return &Shape::String,
            _ => {}
        }
        self
    }

    /// Whether this field has a declared literal default.
    #[inline]
    pub fn has_default(&self) -> bool {
        self.default_bytes().is_some()
    }

    /// The field’s declared literal, if any.
    #[inline]
    pub fn default_value(&self) -> Option<Value> {
        Value::from_bytes(self.default_bytes()?).ok()
    }

    /// Bound collection decoders pass number tokens to the store before conversion.
    pub fn spelled_default(&self) -> Option<Value> {
        #[cfg(exact_field_defaults)]
        if let Shape::Default(inner, value) = self {
            if let Some(text) = &value.number {
                let number = Value::str(text);
                return Some(if matches!(inner.as_ref(), Shape::Option(_)) {
                    Value::some(number)
                } else {
                    number
                });
            }
        }
        self.default_value()
    }

    /// Canonical bytes of the validated literal, if any.
    #[inline]
    pub fn default_bytes(&self) -> Option<&[u8]> {
        #[cfg(exact_field_defaults)]
        if let Shape::Default(_, default) = self {
            return Some(&default.bytes);
        }
        None
    }
}

/// A value as the module sees it, by its declared shape (LLP 1027 D2), in
/// serde_json's form. Keys are sorted, and a repeated key keeps its last value.
pub fn to_json(v: &Value, shape: &Shape) -> Result<serde_json::Value, String> {
    Ok(match (shape.without_default(), v) {
        (Shape::Number, Value::Number(n)) => {
            if !n.is_finite() {
                return Err("a non-finite number".into());
            }
            (*n).into()
        }
        (Shape::Bool, Value::Bool(b)) => (*b).into(),
        (Shape::String, s @ exact_plan::str_value!()) => s.text().into(),
        (Shape::Unit, Value::Unit) | (Shape::Option(_), Value::Option(None)) => {
            serde_json::Value::Null
        }
        (Shape::Option(inner), Value::Option(Some(v))) => to_json(v, inner)?,
        (Shape::List(inner), Value::List(items)) => items
            .iter()
            .map(|i| to_json(i, inner))
            .collect::<Result<Vec<_>, _>>()?
            .into(),
        (Shape::Record(fields), Value::Record(values)) => {
            if fields.len() != values.len() {
                return Err(format!(
                    "a record with {} fields where the shape has {}",
                    values.len(),
                    fields.len()
                ));
            }
            let mut members = serde_json::Map::with_capacity(fields.len());
            for ((name, shape), value) in fields.iter().zip(values.iter()) {
                members.insert(name.clone(), to_json(value, shape)?);
            }
            // Another crate can enable serde_json's preserve_order.
            members.sort_keys();
            members.into()
        }
        _ => return Err("a value outside its declared shape".into()),
    })
}

/// The row of an activity's send that a host reads: the ticket, operation, state type and
/// arguments. A failed conversion keeps the ticket in order, so that the host can answer the
/// refusal after any earlier sends (LLP 1126.001 WP9).
pub fn activity_row(
    plan: &Plan,
    ticket: u64,
    name: &str,
    args: &[(Value, TypesId)],
) -> serde_json::Value {
    let ticket = serde_json::Value::from(ticket.to_string());
    let refused = || serde_json::json!([ticket, "encoding"]);
    let Some((_, ty)) = args.get(1) else {
        return refused();
    };
    let state = plan.str(plan.type_(*ty).name);
    let mut row = vec![ticket.clone(), name.into(), state.into()];
    for (value, ty) in args {
        let shape = Shape::from_plan(plan, *ty).ok();
        let Some(json) = shape.and_then(|shape| to_json(value, &shape).ok()) else {
            return refused();
        };
        row.push(json);
    }
    row.into()
}

/// A value as the runner needs it, from serde_json's form (native callers).
pub fn from_json(j: &serde_json::Value, shape: &Shape) -> Result<Value, String> {
    decode_tree(j, shape, false)
}

/// A value read from a server's JSON into `shape` (LLP 1162.001 D2): a
/// record reads the fields it declares and ignores the rest, and a field
/// that is absent is `none` for an `option`; everything else as [`from_json`].
pub fn project_json(j: &serde_json::Value, shape: &Shape) -> Result<Value, String> {
    decode_tree(j, shape, true)
}

pub(crate) fn from_lean(j: &json::Json, shape: &Shape) -> Result<Value, String> {
    decode_tree(j, shape, false)
}

/// A JSON value tree, as `decode_tree` reads one: the rules are written
/// once, for the lean tree and for serde_json's.
pub(crate) trait Tree: Sized {
    fn kind(&self) -> Kind<'_, Self>;
    /// The member at `name` of an object.
    fn member(&self, name: &str) -> Option<&Self>;
    /// An object's member count.
    fn members(&self) -> usize;
    /// An object's first key (in key order) that `keep` refuses.
    fn first_key(&self, keep: &dyn Fn(&str) -> bool) -> Option<String>;
}

pub(crate) enum Kind<'a, T> {
    Null,
    Bool(bool),
    Number(Option<f64>),
    String(&'a str),
    Array(&'a [T]),
    Object,
}

impl Tree for json::Json {
    fn kind(&self) -> Kind<'_, Self> {
        match self {
            json::Json::Null => Kind::Null,
            json::Json::Bool(b) => Kind::Bool(*b),
            json::Json::Number(_) => Kind::Number(self.as_f64()),
            json::Json::String(s) => Kind::String(s),
            json::Json::Array(items) => Kind::Array(items),
            json::Json::Object(_) => Kind::Object,
        }
    }
    fn member(&self, name: &str) -> Option<&Self> {
        self.get(name)
    }
    fn members(&self) -> usize {
        self.as_object().map_or(0, json::Object::len)
    }
    fn first_key(&self, keep: &dyn Fn(&str) -> bool) -> Option<String> {
        self.as_object()?.keys().find(|k| !keep(k)).cloned()
    }
}

impl Tree for serde_json::Value {
    fn kind(&self) -> Kind<'_, Self> {
        match self {
            serde_json::Value::Null => Kind::Null,
            serde_json::Value::Bool(b) => Kind::Bool(*b),
            serde_json::Value::Number(n) => Kind::Number(n.as_f64()),
            serde_json::Value::String(s) => Kind::String(s),
            serde_json::Value::Array(items) => Kind::Array(items),
            serde_json::Value::Object(_) => Kind::Object,
        }
    }
    fn member(&self, name: &str) -> Option<&Self> {
        self.get(name)
    }
    fn members(&self) -> usize {
        self.as_object().map_or(0, serde_json::Map::len)
    }
    fn first_key(&self, keep: &dyn Fn(&str) -> bool) -> Option<String> {
        self.as_object()?.keys().find(|k| !keep(k)).cloned()
    }
}

fn decode_tree<T: Tree>(j: &T, shape: &Shape, project: bool) -> Result<Value, String> {
    #[cfg(exact_skipped_lists)]
    if let Kind::String(text) = j.kind() {
        shape.admits_text(text)?;
    }
    #[cfg(exact_skipped_lists)]
    if let Kind::Array(items) = j.kind() {
        shape.admits_items(items.len())?;
    }
    let shape = shape.without_default();
    Ok(match (shape, j.kind()) {
        (Shape::Number, Kind::Number(n)) => {
            let n = n.ok_or("a number out of range")?;
            if !n.is_finite() {
                return Err("a non-finite number".into());
            }
            Value::Number(n)
        }
        (Shape::Bool, Kind::Bool(b)) => Value::Bool(b),
        (Shape::String, Kind::String(s)) => Value::str(s),
        (Shape::Unit, Kind::Null) => Value::Unit,
        (Shape::Option(_), Kind::Null) => Value::Option(None),
        (Shape::Option(inner), _) => Value::Option(Some(Rc::new(decode_tree(j, inner, project)?))),
        (Shape::List(inner), Kind::Array(items)) => Value::list(
            items
                .iter()
                .map(|i| decode_tree(i, inner, project))
                .collect::<Result<_, _>>()?,
        ),
        (Shape::Record(fields), Kind::Object) => {
            let mut values = Vec::with_capacity(fields.len());
            let mut omitted = 0usize;
            for (name, shape) in fields {
                let v = match (j.member(name), shape) {
                    (Some(v), _) => decode_tree(v, shape, project),
                    (None, _) if shape.has_default() => {
                        omitted += 1;
                        shape
                            .default_value()
                            .ok_or_else(|| "invalid field default".into())
                    }
                    (None, Shape::Option(_)) if project => Ok(Value::Option(None)),
                    (None, _) => return Err(format!("field `{name}` is missing")),
                };
                values.push(v.map_err(|e| format!("field `{name}`: {e}"))?);
            }
            if !project && j.members() != fields.len() - omitted {
                let extra = j
                    .first_key(&|k| fields.iter().any(|(n, _)| n == k))
                    .unwrap_or_default();
                return Err(format!("field `{extra}` is not in the shape"));
            }
            Value::record(values)
        }
        (shape, other) => {
            return Err(format!(
                "expected {}, got {}",
                describe(shape),
                match other {
                    Kind::Null => "null",
                    Kind::Bool(_) => "a bool",
                    Kind::Number(_) => "a number",
                    Kind::String(_) => "a string",
                    Kind::Array(_) => "an array",
                    Kind::Object => "an object",
                }
            ))
        }
    })
}

fn describe(shape: &Shape) -> String {
    match shape {
        Shape::Number => "a number".into(),
        Shape::Bool => "a bool".into(),
        Shape::String => "a string".into(),
        Shape::Unit => "null".into(),
        Shape::Option(inner) => format!("null or {}", describe(inner)),
        Shape::List(_) => "an array".into(),
        Shape::Record(_) => "an object".into(),
        #[cfg(exact_field_defaults)]
        Shape::Default(inner, _) => describe(inner),
        #[cfg(exact_skipped_lists)]
        Shape::Skip(inner, _) | Shape::AtMost(inner, _) => describe(inner),
        #[cfg(exact_skipped_lists)]
        Shape::OneOf(_) => describe(&Shape::String),
    }
}
