use crate::Refusal;

/// One argument that a `canvas` passes to its surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arg {
    pub name: &'static str,
    kind: Kind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Number,
    String,
    Boolean,
    Color,
}
impl Arg {
    pub const fn number(name: &'static str) -> Self {
        Self {
            name,
            kind: Kind::Number,
        }
    }
    pub const fn string(name: &'static str) -> Self {
        Self {
            name,
            kind: Kind::String,
        }
    }
    pub const fn boolean(name: &'static str) -> Self {
        Self {
            name,
            kind: Kind::Boolean,
        }
    }
    /// A colour that the page names with `color("…")`.
    pub const fn color(name: &'static str) -> Self {
        Self {
            name,
            kind: Kind::Color,
        }
    }
    fn kind(&self) -> &'static str {
        match self.kind {
            Kind::Number => "number",
            Kind::String => "string",
            Kind::Boolean => "boolean",
            Kind::Color => "color",
        }
    }
}

/// The values of [`Surface::ARGS`](crate::Surface::ARGS), by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args {
    values: Vec<(&'static str, Value)>,
}
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Number(f64),
    String(String),
    Boolean(bool),
    Color([u8; 4]),
}
impl Args {
    pub fn with_boolean(mut self, name: &'static str, value: bool) -> Self {
        self.values.push((name, Value::Boolean(value)));
        self
    }
    pub fn boolean(&self, name: &str) -> Result<bool, Refusal> {
        match self.values.iter().find(|(n, _)| *n == name) {
            Some((_, Value::Boolean(value))) => Ok(*value),
            _ => Err(missing(name, "boolean")),
        }
    }
    pub fn with_color(mut self, name: &'static str, rgba: [u8; 4]) -> Self {
        self.values.push((name, Value::Color(rgba)));
        self
    }
    /// Red, green, blue and alpha in sRGB, as they show at the canvas's place: under its
    /// `color-scheme`, and under the scheme that the app or the system has now. The channels are
    /// not multiplied by alpha.
    pub fn color(&self, name: &str) -> Result<[u8; 4], Refusal> {
        match self.values.iter().find(|(n, _)| *n == name) {
            Some((_, Value::Color(rgba))) => Ok(*rgba),
            _ => Err(missing(name, "color")),
        }
    }
    pub fn with_number(mut self, name: &'static str, value: f64) -> Self {
        self.values.push((name, Value::Number(value)));
        self
    }
    pub fn with_string(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.values.push((name, Value::String(value.into())));
        self
    }
    pub fn number(&self, name: &str) -> Result<f64, Refusal> {
        match self.values.iter().find(|(n, _)| *n == name) {
            Some((_, Value::Number(value))) => Ok(*value),
            _ => Err(missing(name, "number")),
        }
    }
    pub fn string(&self, name: &str) -> Result<&str, Refusal> {
        match self.values.iter().find(|(n, _)| *n == name) {
            Some((_, Value::String(value))) => Ok(value),
            _ => Err(missing(name, "string")),
        }
    }
    /// Reads what a host's engine wrote: the name, the type and the value of each argument,
    /// each a little-endian `u32` length and that many bytes. A number's value is its `f64`.
    /// A boolean is one byte, 0 for false or 1 for true. A color is its four bytes.
    #[doc(hidden)]
    pub fn read(surface: &str, declared: &[Arg], mut bytes: &[u8]) -> Result<Self, Refusal> {
        let mut fields = Vec::new();
        while let Some((length, rest)) = bytes.split_first_chunk() {
            let Some(field) = rest.split_at_checked(u32::from_le_bytes(*length) as usize) else {
                break;
            };
            fields.push(field.0);
            bytes = field.1;
        }
        let text = |bytes| std::str::from_utf8(bytes).unwrap_or_default();
        let (rows, _) = fields.as_chunks::<3>();
        check(
            surface,
            declared,
            rows.iter().map(|[name, kind, _]| (text(name), text(kind))),
        )?;
        let mut args = Self::default();
        for arg in declared {
            let value = rows.iter().find(|row| text(row[0]) == arg.name);
            let value = value.map_or(&[][..], |row| row[2]);
            args = match arg.kind {
                Kind::Number => {
                    let bytes = value.try_into().map_err(|_| missing(arg.name, "number"))?;
                    args.with_number(arg.name, f64::from_le_bytes(bytes))
                }
                Kind::String => args.with_string(arg.name, text(value)),
                Kind::Color => {
                    let rgba = value.try_into().map_err(|_| missing(arg.name, "color"))?;
                    args.with_color(arg.name, rgba)
                }
                Kind::Boolean => match value {
                    [0] => args.with_boolean(arg.name, false),
                    [1] => args.with_boolean(arg.name, true),
                    _ => {
                        return Err(format!(
                            "Invalid boolean for {surface}.{}. Expected one byte, 0 or 1.",
                            arg.name
                        )
                        .into());
                    }
                },
            };
        }
        Ok(args)
    }
}

fn missing(name: &str, kind: &str) -> Refusal {
    format!("The canvas passes no {kind} named {name}. Declare it in ARGS.").into()
}

/// Refuses the arguments that a `canvas` passes, each a name and a type, unless they are the
/// declared ones. An empty type is one that the compiler does not know.
#[doc(hidden)]
pub fn check<'a>(
    surface: &str,
    declared: &[Arg],
    passed: impl Iterator<Item = (&'a str, &'a str)> + Clone,
) -> Result<(), Refusal> {
    let names: Vec<_> = declared.iter().map(|arg| arg.name).collect();
    let takes = match names.split_last() {
        None => "no arguments".into(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    };
    for (name, kind) in passed.clone() {
        let why = match declared.iter().find(|arg| arg.name == name) {
            None if name.is_empty() => format!("{takes}, each by its name"),
            None => format!("{takes}, not {name}"),
            Some(arg) if !kind.is_empty() && kind != arg.kind() => {
                format!("{name} as a {}, not a {kind}", arg.kind())
            }
            Some(_) if passed.clone().filter(|(n, _)| *n == name).count() > 1 => {
                format!("{name} once")
            }
            Some(_) => continue,
        };
        return Err(format!("surface {surface} takes {why}.").into());
    }
    let lacks = names
        .iter()
        .find(|name| !passed.clone().any(|(n, _)| n == **name));
    lacks.map_or(Ok(()), |name| {
        Err(format!("surface {surface} takes {takes}. Pass {name}.").into())
    })
}
