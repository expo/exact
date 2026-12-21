//! Names belong to the contract. Only spellings at host declaration and use sites change.
use super::*;
use crate::{is_ident, SchemaError};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Position {
    Type,
    Argument,
    Field,
    CommandArgument,
    Operation,
    Value,
    Case,
}
use Position::*;

struct Host {
    language: &'static str,
    keywords: &'static [&'static str],
    conflicts: &'static [(Position, &'static [&'static str])],
}

macro_rules! words {
    ($($name:ident)*) => { &[$(stringify!($name)),*] };
}

const SWIFT: Host = Host {
    language: "Swift",
    keywords: words![
        Any Protocol Self Type any as associatedtype async await break case catch class
        continue default defer deinit do each else enum extension fallthrough false
        fileprivate for func guard if import in init inout internal is let nil open operator
        precedencegroup private protocol public repeat rethrows return self some static
        struct subscript super switch throw throws true try typealias var where while
    ],
    conflicts: &[
        (Argument, &["validate", "ModuleCallError"]),
        (Field, &["CodingKeys"]),
        (Value, &["context", "destroy"]),
        (Case, &["rawValue", "RawValue", "allCases", "AllCases"]),
        (
            Type,
            words![
                AsyncStream Bool CallContext CallbackAuthority CancellationError CaseIterable
                Codable CodingKeys Command Data Decodable Double Equatable ExactByteLayout
                ExactLatestSamples ExactModule ExactModuleSlice ExactNativeEvents ExactNativeFactory
                ExactNativeInstance Int64 JSONDecoder JSONEncoder JSONSerialization ModuleCallError
                ModuleHandleRef Props Self Sendable String Swift Task UInt32 UInt64 UInt8 Void
            ],
        ),
    ],
};

const KOTLIN: Host = Host {
    language: "Kotlin",
    keywords: words![
        as break class continue do else false for fun if in interface is null object package
        return super this throw true try typealias typeof val var when while
    ],
    conflicts: &[(
        Type,
        words![Answer Arguments Boolean ByteArray ExactCommand ExactModuleContext List Long Unit],
    )],
};

const TYPESCRIPT: Host = Host {
    language: "TypeScript",
    keywords: words![
        any arguments await bigint break case catch class const continue debugger default
        delete do else enum eval export extends false finally for function if implements
        import in instanceof interface intrinsic let never new null object package private
        protected public return static super switch symbol this throw true try typeof
        undefined unknown var void while with yield
    ],
    conflicts: &[
        (
            Type,
            words![Array ExactHandle Promise Uint8Array boolean number string],
        ),
        (Operation, &["calls"]),
    ],
};

const RUST: Host = Host {
    language: "Rust",
    keywords: words![
        Self abstract as async await become box break const continue crate do dyn else enum
        extern false final fn for gen if impl in let loop macro match mod move mut override
        priv pub ref return self static struct super trait true try type typeof unsafe
        unsized use virtual where while yield
    ],
    conflicts: &[
        (
            Type,
            words![
                Context Editor Err Fields Json Ok Operations Option Presentations Presenter Provider
                RequestCamera Result Send Service Some Sync UI VIEWS Vec WriteText
                bool f64 i64 u64 u8
            ],
        ),
        (Operation, &["destroy"]),
        (CommandArgument, &["target"]),
    ],
};

const HOSTS: &[Host] = &[SWIFT, KOTLIN, TYPESCRIPT, RUST];

fn quoted<'a>(host: &'static Host, name: &'a str) -> impl fmt::Display + 'a {
    fmt::from_fn(move |f| {
        if host.keywords.contains(&name) {
            write!(f, "`{name}`")
        } else {
            f.write_str(name)
        }
    })
}

/// Backticks are source syntax. Keep the original name for dispatch and coding keys.
pub fn swift_member(name: &str) -> impl fmt::Display + '_ {
    quoted(&SWIFT, name)
}

/// Call sites accept bare keyword labels except for the argument modifier.
pub fn swift_label(name: &str) -> &str {
    match name {
        "inout" => "`inout`",
        _ => name,
    }
}

pub(crate) fn kotlin(name: &str) -> impl fmt::Display + '_ {
    quoted(&KOTLIN, name)
}

// '$' cannot occur in a schema identifier, so aliases never hide declared names.
pub(super) fn ts(name: &str) -> Cow<'_, str> {
    if TYPESCRIPT.keywords.contains(&name) {
        format!("${name}").into()
    } else {
        name.into()
    }
}

pub(super) fn rust<'a>(name: impl Into<Cow<'a, str>>) -> Cow<'a, str> {
    let name = name.into();
    match name.as_ref() {
        // Rust excludes these paths from raw identifiers.
        "crate" | "self" | "Self" | "super" => format!("__{name}").into(),
        word if RUST.keywords.contains(&word) => format!("r#{word}").into(),
        _ => name,
    }
}

fn conflict(name: &str, at: Position) -> Option<&'static Host> {
    HOSTS.iter().find(|host| {
        host.conflicts.iter().any(|&(position, names)| {
            (at == position || (position == Field && matches!(at, Argument | CommandArgument)))
                && names.contains(&name)
        })
    })
}

pub(crate) fn check(
    name: &str,
    at: Position,
    path: impl FnOnce() -> String,
    errors: &mut Vec<SchemaError>,
) {
    let Some(host) = conflict(name, at) else {
        return;
    };
    errors.push(SchemaError {
        code: "module.schema.reserved",
        path: path(),
        message: format!(
            "`{name}` conflicts with a generated {} binding",
            host.language
        ),
        fix: format!("rename `{name}` to a distinct identifier such as `{name}Value`"),
    });
}

pub(crate) fn fields(
    fields: &[FieldDecl],
    at: Position,
    known: &BTreeSet<&str>,
    path: impl Fn(&str) -> String,
    errors: &mut Vec<SchemaError>,
) {
    let mut seen = BTreeSet::new();
    for field in fields {
        let name = field.name.as_str();
        let path = || path(name);
        // Arguments may start with underscores, but a discard cannot hold a value.
        let identifier = if at == Field {
            name
        } else {
            name.trim_start_matches('_')
        };
        if !is_ident(identifier) || (fields.len() > 1 && !seen.insert(snake_ident(name))) {
            errors.push(SchemaError {
                code: "module.schema.field",
                path: path(),
                message: format!("`{name}` must be a distinct field identifier on every host"),
                fix: "use a distinct name starting with an ASCII letter, such as `itemValue`"
                    .into(),
            });
        }
        check(name, at, path, errors);
        crate::validate_type_ref(&field.ty, known, &path, errors);
    }
}

pub(crate) fn variants(e: &EnumDecl, errors: &mut Vec<SchemaError>) {
    let mut swift = BTreeSet::new();
    let mut kotlin = BTreeSet::new();
    let mut rust = BTreeSet::new();
    for name in &e.members {
        let case = SwiftCaseIdent(name).to_string();
        let constant = UpperSnake(name).to_string();
        let path = || format!("enums.{}.{name}", e.name);
        check(&case, Case, path, errors);
        if !is_ident(&case)
            || !is_ident(&constant)
            || !swift.insert(case)
            || !kotlin.insert(constant)
            || !rust.insert(pascal_slug(name))
        {
            errors.push(SchemaError {
                code: "module.schema.enum-member",
                path: path(),
                message: "enum members must generate distinct identifiers on every host".into(),
                fix: "use a distinct name such as `ready` or `in-progress`".into(),
            });
        }
    }
}

#[cfg(test)]
mod tests;
