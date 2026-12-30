//! The plan's value encoding and typed conversion trait for generated `exact_types`.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Bool(bool),
    Text(String),
    Unit,
    Option(Option<Box<Value>>),
    List(Vec<Value>),
    Record(Vec<Value>),
}

/// The depth that Exact reads.
const DEEPEST: u32 = 64;

impl Value {
    pub fn some(value: Value) -> Self {
        Self::Option(Some(Box::new(value)))
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Number(n) => {
                out.push(0);
                out.extend(n.to_le_bytes());
            }
            Self::Bool(b) => out.extend([1, u8::from(*b)]),
            Self::Text(text) => {
                count(2, text.len(), out);
                out.extend(text.as_bytes());
            }
            Self::Unit => out.push(3),
            Self::Option(None) => out.push(4),
            Self::Option(Some(value)) => {
                out.push(5);
                value.encode(out);
            }
            Self::List(items) => all(6, items, out),
            Self::Record(items) => all(7, items, out),
        }
    }

    /// Reads exactly one value.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes;
        let value = read(&mut rest, 0)?;
        rest.is_empty().then_some(value)
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn boolean(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub(crate) fn whole(&self) -> Option<u64> {
        self.number().map(|n| n as u64)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

/// Internal conversion between typed Rust values and plan-encoded [`Value`]s.
pub trait ContractValue: Sized {
    fn to_value(&self) -> Value;
    fn from_value(value: &Value) -> Option<Self>;
}

impl ContractValue for f64 {
    fn to_value(&self) -> Value {
        Value::Number(*self)
    }
    fn from_value(value: &Value) -> Option<Self> {
        value.number()
    }
}

impl ContractValue for bool {
    fn to_value(&self) -> Value {
        Value::Bool(*self)
    }
    fn from_value(value: &Value) -> Option<Self> {
        value.boolean()
    }
}

impl ContractValue for String {
    fn to_value(&self) -> Value {
        Value::Text(self.clone())
    }
    fn from_value(value: &Value) -> Option<Self> {
        value.text().map(str::to_owned)
    }
}

impl ContractValue for () {
    fn to_value(&self) -> Value {
        Value::Unit
    }
    fn from_value(value: &Value) -> Option<Self> {
        matches!(value, Value::Unit).then_some(())
    }
}

impl<T: ContractValue> ContractValue for Option<T> {
    fn to_value(&self) -> Value {
        self.as_ref()
            .map_or(Value::Option(None), |v| Value::some(v.to_value()))
    }
    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Option(None) => Some(None),
            Value::Option(Some(v)) => T::from_value(v).map(Some),
            _ => None,
        }
    }
}

impl<T: ContractValue> ContractValue for Vec<T> {
    fn to_value(&self) -> Value {
        Value::List(self.iter().map(T::to_value).collect())
    }
    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::List(items) => items.iter().map(T::from_value).collect(),
            _ => None,
        }
    }
}

fn count(tag: u8, length: usize, out: &mut Vec<u8>) {
    let length = u32::try_from(length).expect("a value of at most 4 GB");
    out.push(tag);
    out.extend(length.to_le_bytes());
}

fn all(tag: u8, items: &[Value], out: &mut Vec<u8>) {
    count(tag, items.len(), out);
    for item in items {
        item.encode(out);
    }
}

fn read(rest: &mut &[u8], depth: u32) -> Option<Value> {
    if depth > DEEPEST {
        return None;
    }
    let [tag] = take(rest)?;
    let length = |rest: &mut &[u8]| Some(u32::from_le_bytes(take(rest)?) as usize);
    Some(match tag {
        0 => Value::Number(f64::from_le_bytes(take(rest)?)),
        1 => Value::Bool(take::<1>(rest)? != [0]),
        2 => {
            let length = length(rest)?;
            let (text, after) = rest.split_at_checked(length)?;
            *rest = after;
            Value::Text(std::str::from_utf8(text).ok()?.into())
        }
        3 => Value::Unit,
        4 => Value::Option(None),
        5 => Value::some(read(rest, depth + 1)?),
        6 | 7 => {
            let length = length(rest)?;
            let items = (0..length).map(|_| read(rest, depth + 1)).collect();
            let items: Option<Vec<_>> = items;
            (if tag == 6 { Value::List } else { Value::Record })(items?)
        }
        _ => return None,
    })
}

fn take<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (taken, after) = rest.split_first_chunk()?;
    *rest = after;
    Some(*taken)
}

#[cfg(test)]
mod tests {
    use super::Value;

    #[test]
    fn it_is_the_plans_encoding() {
        let value = Value::Record(vec![
            Value::Number(-1.5),
            Value::Bool(true),
            "héllo".into(),
            Value::Unit,
            Value::Option(None),
            Value::some(Value::List(vec!["".into(), Value::Number(9e15)])),
        ]);
        let mut bytes = Vec::new();
        value.encode(&mut bytes);
        let plan = exact_plan::Value::from_bytes(&bytes).expect("the plan reads it");
        assert_eq!(plan.to_bytes(), bytes);
        assert_eq!(Value::decode(&bytes), Some(value));
        for end in 0..bytes.len() {
            assert_eq!(Value::decode(&bytes[..end]), None, "cut at {end}");
        }
    }
}
