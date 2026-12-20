//! Every byte of a bundle is attributed to a group (LLP 1172.006 E9): a Rust crate, the Swift
//! module, a generated source location, the system imports, the linker's own, a resource, or
//! the headers and link edit that no symbol owns. `apple/ledger.toml` caps each device group.
use crate::Result;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::{fs, path::Path};

mod v0;

pub type Ledger = BTreeMap<String, u64>;

/// What the link map's symbols do not cover in the stripped executable.
pub const UNOWNED: &str = "headers-alignment-and-linkedit";
/// Remapped generated source locations are stable under the named code ceiling.
pub const BUILD_PATHS: &str = "build-source-paths";
const RESOURCE: &str = "resource:";

/// The executable's groups, from the link map written before stripping, and each other file of
/// the bundle as a resource.
pub fn of_bundle(map: &Path, bundle: &Path, executable: &Path) -> Result<Ledger> {
    // The linker writes literal-string bytes into the map without UTF-8 escaping.
    let bytes = fs::read(map).map_err(|e| format!("read {}: {e}", map.display()))?;
    let size = fs::metadata(executable).map_err(|e| e.to_string())?.len();
    let app_module = bundle_scene_module(bundle);
    let mut ledger = of_link_map_for_module(&bytes, size, app_module.as_deref())?;
    resources(bundle, bundle, executable, &mut ledger)?;
    Ok(ledger)
}

fn bundle_scene_module(bundle: &Path) -> Option<String> {
    let plist = fs::read_to_string(bundle.join("Info.plist")).ok()?;
    let after = plist.split_once("<key>UISceneDelegateClassName</key>")?.1;
    let start = after.find("<string>")? + "<string>".len();
    let value = after[start..].split_once("</string>")?.0.trim();
    let (module, _) = value.rsplit_once('.')?;
    (!module.is_empty()).then(|| module.to_owned())
}

fn resources(
    directory: &Path,
    bundle: &Path,
    executable: &Path,
    ledger: &mut Ledger,
) -> Result<()> {
    for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            resources(&path, bundle, executable, ledger)?;
        } else if path != executable {
            let name = path.strip_prefix(bundle).map_err(|e| e.to_string())?;
            let bytes = fs::metadata(&path).map_err(|e| e.to_string())?.len();
            ledger.insert(format!("{RESOURCE}{}", name.display()), bytes);
        }
    }
    Ok(())
}

/// The crate a Rust symbol's path starts in, from either mangling.
pub fn rust_crate(name: &str) -> Option<&str> {
    rust_crate_bytes(name.as_bytes())
}

fn rust_crate_bytes(name: &[u8]) -> Option<&str> {
    if let Some(rest) = name.strip_prefix(b"__ZN") {
        return identifier_tail(rest).map(|(n, _)| n);
    }
    let rest = name.strip_prefix(b"__R")?;
    // A crate root is `C`, an optional `s<base62>_` disambiguator, then a length-prefixed name.
    let mut pos = 0;
    while let Some(rel) = rest[pos..].iter().position(|&b| b == b'C') {
        pos += rel + 1;
        let mut tail = &rest[pos..];
        if let Some(after) = tail.strip_prefix(b"s") {
            let Some(us) = after.iter().position(|&b| b == b'_') else {
                continue;
            };
            tail = &after[us + 1..];
        }
        if let Some((ident, _)) = identifier_tail(tail) {
            return Some(ident);
        }
    }
    None
}

fn identifier_tail(text: &[u8]) -> Option<(&str, &[u8])> {
    let mut length = 0usize;
    let mut digits = 0usize;
    while let Some(&b) = text.get(digits).filter(|b| b.is_ascii_digit()) {
        length = length.checked_mul(10)?.checked_add(usize::from(b - b'0'))?;
        digits += 1;
    }
    let name = (length > 0)
        .then(|| text.get(digits..digits + length))
        .flatten()?;
    let (&first, rest) = name.split_first()?;
    ((first.is_ascii_alphabetic() || first == b'_')
        && rest.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_'))
    .then(|| {
        std::str::from_utf8(name)
            .ok()
            .map(|n| (n, &text[digits + length..]))
    })
    .flatten()
}

fn link_map_rows(map: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut section: &[u8] = b"";
    map.strip_suffix(b"\n")
        .unwrap_or(map)
        .split(|&b| b == b'\n')
        .filter_map(move |line| {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if let Some(h) = line.strip_prefix(b"# ") {
                if h.ends_with(b":") {
                    section = h;
                }
                return None;
            }
            Some((section, line))
        })
}

#[inline]
fn split_byte(raw: &[u8], delim: u8) -> Option<(&[u8], &[u8])> {
    let i = raw.iter().position(|&b| b == delim)?;
    Some((&raw[..i], &raw[i + 1..]))
}

#[inline(always)]
fn parse_radix(raw: &[u8], radix: u32) -> Option<u64> {
    let s = raw.trim_ascii();
    let s = if radix == 16 {
        s.strip_prefix(b"0x").unwrap_or(s)
    } else {
        s
    };
    (!s.is_empty()).then(|| {
        s.iter().try_fold(0u64, |acc, &b| {
            acc.checked_mul(u64::from(radix))?
                .checked_add(u64::from((b as char).to_digit(radix)?))
        })
    })?
}

fn hex_u64(raw: &[u8]) -> Option<u64> {
    parse_radix(raw, 16)
}

type GroupKey<'a> = (&'static str, &'a str);

fn classify_object<'a>(object: &'a str, swift: Option<&'a str>) -> (bool, GroupKey<'a>) {
    if object == "linker synthesized" {
        (false, ("", "linker-synthesized"))
    } else if object.ends_with(".tbd")
        || object.ends_with(".dylib")
        || object.contains(".framework/")
    {
        (false, ("", "system-imports"))
    } else if let Some(module) = swift {
        (false, ("swift:", module))
    } else if object.contains("compiler_builtins") {
        (false, ("", "rust:compiler_builtins"))
    } else if object.contains(".a(") {
        let label = if object.contains("libExactTransport.a(") {
            "swift:ExactTransport"
        } else if object.contains("libExactVectors.a(") {
            "swift:ExactVectors"
        } else {
            "rust-unnamed-data"
        };
        (true, ("", label))
    } else if stem_matches_module(Path::new(object), "ExactHello") {
        (false, ("", "swift:ExactHello"))
    } else {
        let file = Path::new(object)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(object);
        (false, ("object:", file))
    }
}

fn format_key((prefix, name): GroupKey<'_>) -> String {
    let mut out = String::with_capacity(prefix.len() + name.len());
    out.push_str(prefix);
    out.push_str(name);
    out
}

struct Obj<'a> {
    path: Cow<'a, str>,
    flags: u8,
    exact_swift: Option<&'a str>,
    fallback_swift: Option<&'a str>,
    fallback_bytes: u64,
}

/// Groups the map's live symbols; what they leave of `total` is `UNOWNED`.
pub fn of_link_map(bytes: &[u8], total: u64) -> Result<Ledger> {
    of_link_map_for_module(bytes, total, None)
}

/// Groups the map's live symbols using an explicit app Swift module when known
/// (such as from `Info.plist`), falling back to link-map inference otherwise.
pub fn of_link_map_for_module(
    bytes: &[u8],
    total: u64,
    app_module: Option<&str>,
) -> Result<Ledger> {
    // Flags: 1=archive, 2=dot_o, 4=exact_host, 8=has_swift, 16=has_fallback.
    let mut dense: Vec<Option<Obj<'_>>> = Vec::with_capacity(256);
    let mut sparse: HashMap<u32, Obj<'_>> = HashMap::new();
    // Mach-O zero-fill sections occupy virtual memory but no bytes in the file.
    let mut zero_fill = Vec::new();
    let mut rust_counts: HashMap<&str, u64> = HashMap::with_capacity(64);
    let mut last_rust = ("", 0u64);
    let mut build_paths: Option<u64> = None;
    let mut live = 0u64;
    for (section, raw) in link_map_rows(bytes) {
        if section == b"Object files:" {
            if let Some((index, path)) = raw
                .strip_prefix(b"[")
                .and_then(|l| split_byte(l, b']'))
                .and_then(|(i, p)| Some((u32::try_from(parse_radix(i, 10)?).ok()?, p)))
            {
                let path = String::from_utf8_lossy(path.trim_ascii());
                let is_archive = path.contains(".a(");
                let is_dot_o = path.ends_with(".o") && !is_archive;
                let is_host = is_dot_o
                    && Path::new(path.as_ref()).file_name() == Some("ExactHost.o".as_ref());
                let obj = Obj {
                    path,
                    flags: u8::from(is_archive)
                        | (u8::from(is_dot_o) << 1)
                        | (u8::from(is_host) << 2),
                    exact_swift: None,
                    fallback_swift: None,
                    fallback_bytes: 0,
                };
                if (index as usize) < 65_536 {
                    if index as usize >= dense.len() {
                        dense.resize_with(index as usize + 1, || None);
                    }
                    dense[index as usize] = Some(obj);
                } else {
                    sparse.insert(index, obj);
                }
            }
            continue;
        }
        if section == b"Sections:" {
            let row = String::from_utf8_lossy(raw);
            let mut f = row.split_whitespace();
            let (start, size) = (
                f.next().and_then(|s| hex_u64(s.as_bytes())),
                f.next().and_then(|s| hex_u64(s.as_bytes())),
            );
            if f.next() == Some("__DATA")
                && matches!(f.next(), Some("__bss" | "__common" | "__thread_bss"))
            {
                if let (Some(start), Some(size)) = (start, size) {
                    zero_fill.push(start..start.saturating_add(size));
                }
            }
            continue;
        }
        if section != b"Symbols:" {
            continue;
        }
        let Some((addr, size_b, rest)) =
            split_byte(raw, b'\t').and_then(|(a, r)| split_byte(r, b'\t').map(|(s, r)| (a, s, r)))
        else {
            continue;
        };
        if !zero_fill.is_empty()
            && hex_u64(addr).is_some_and(|a| zero_fill.iter().any(|r| r.contains(&a)))
        {
            continue;
        }
        let Some((size, (idx, name_b))) =
            hex_u64(size_b).zip(rest.strip_prefix(b"[").and_then(|l| split_byte(l, b']')))
        else {
            continue;
        };
        let Some(obj) = parse_radix(idx, 10)
            .and_then(|v| u32::try_from(v).ok())
            .and_then(|id| {
                dense
                    .get_mut(id as usize)
                    .and_then(Option::as_mut)
                    .or_else(|| sparse.get_mut(&id))
            })
        else {
            let line = String::from_utf8_lossy(raw);
            return Err(format!("link map names no object file for {line}").into());
        };
        let name_b = name_b.trim_ascii();
        if obj.flags & 2 != 0 {
            if name_b.starts_with(b"_$s")
                || name_b.starts_with(b"$s")
                || name_b.starts_with(b"l_$s")
            {
                obj.flags |= 8;
            }
            if obj.exact_swift.is_none() {
                if let Some((module, tail)) = name_b.strip_prefix(b"_$s").and_then(identifier_tail)
                {
                    let is_host = obj.flags & 4 != 0;
                    if stem_matches_module(Path::new(obj.path.as_ref()), module)
                        || (is_host
                            && (tail.starts_with(b"11AppDelegate")
                                || tail.starts_with(b"13SceneDelegate")))
                    {
                        obj.exact_swift = Some(module);
                    } else if is_host && obj.fallback_swift.is_none() {
                        obj.fallback_swift = Some(module);
                    }
                }
            }
        }
        live += size;
        if let Some(krate) = rust_crate_bytes(name_b) {
            if krate == last_rust.0 {
                last_rust.1 += size;
            } else {
                if !last_rust.0.is_empty() {
                    *rust_counts.entry(last_rust.0).or_insert(0) += last_rust.1;
                }
                last_rust = (krate, size);
            }
        } else if obj.flags & 1 != 0
            && name_b.starts_with(b"literal string: exact3/generated/")
            && name_b.ends_with(b".rs")
        {
            *build_paths.get_or_insert(0) += size;
        } else {
            obj.flags |= 16;
            obj.fallback_bytes += size;
        }
    }
    if live > total {
        return Err(format!("link-map symbols {live} exceed executable bytes {total}").into());
    }
    if !last_rust.0.is_empty() {
        *rust_counts.entry(last_rust.0).or_insert(0) += last_rust.1;
    }
    let mut ledger = Ledger::new();
    for (krate, size) in rust_counts {
        *ledger.entry(format_key(("rust:", krate))).or_default() += size;
    }
    if let Some(size) = build_paths {
        *ledger.entry(BUILD_PATHS.to_owned()).or_default() += size;
    }
    for obj in dense
        .iter()
        .flatten()
        .chain(sparse.values())
        .filter(|o| o.flags & 16 != 0)
    {
        let swift = (obj.flags & 2 != 0).then(|| {
            app_module
                .filter(|m| {
                    obj.flags & 4 != 0
                        || (obj.flags & 8 != 0
                            && stem_matches_module(Path::new(obj.path.as_ref()), m))
                })
                .or(obj.exact_swift)
                .or(obj.fallback_swift)
        });
        // An object fallback and a mangled symbol can name the same group.
        let key = classify_object(obj.path.as_ref(), swift.flatten()).1;
        if key.0.is_empty() {
            if let Some(slot) = ledger.get_mut(key.1) {
                *slot += obj.fallback_bytes;
                continue;
            }
        }
        *ledger.entry(format_key(key)).or_default() += obj.fallback_bytes;
    }
    ledger.insert(UNOWNED.into(), total - live);
    Ok(ledger)
}

fn stem_matches_module(path: &Path, module: &str) -> bool {
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|stem| {
            stem == module
                || stem
                    .strip_prefix(module)
                    .is_some_and(|r| r.starts_with('-'))
        })
}

#[cfg(test)]
fn group(name: &str, object: &str, swift_object: Option<&str>) -> String {
    let (is_archive, base) = classify_object(object, swift_object);
    let key = if let Some(krate) = rust_crate(name) {
        ("rust:", krate)
    } else if is_archive
        && name.starts_with("literal string: exact3/generated/")
        && name.ends_with(".rs")
    {
        ("", BUILD_PATHS)
    } else {
        base
    };
    format_key(key)
}

/// What a release link of a product on the incremental core must not hold (LLP 1190 C8),
/// by group and crate: the parsers a shipped plan does not need, the symbolizer the
/// standard panic hook keeps, URL and routing tables, motion, the standard library, and
/// the copied engine with the adapter that enters it. A name ending `_` is a prefix.
pub const FORBIDDEN: &[(&str, &[&str])] = &[
    ("css-parser", &["cssparser"]),
    ("json-parser", &["serde_json"]),
    (
        "symbolizer",
        &["gimli", "rustc_demangle", "addr2line", "object"],
    ),
    (
        "routing",
        &[
            "url",
            "idna",
            "icu_",
            "percent_encoding",
            "utf8_iter",
            "zerovec",
        ],
    ),
    ("motion", &["exact_motion"]),
    ("std", &["std"]),
    ("copied-engine", &["exact_kernel", "exact_runner", "taffy"]),
];

/// Entry points whose presence among a link's live symbols shows a forbidden group is
/// reachable, each a fragment of a symbol's name: the current engine's link registry and
/// its rows, the panic hook that keeps the symbolizer, and the parsers' entries.
pub const SENTINELS: &[(&str, &str)] = &[
    ("copied-engine", "_exact_links_"),
    ("symbolizer", "3std9panicking12default_hook"),
    ("json-parser", "10serde_json2de"),
    ("css-parser", "9cssparser6parser"),
    ("routing", "3url6parser"),
];

/// The forbidden group and crate a crate name belongs to.
fn forbidden_crate(name: &str) -> Option<(&'static str, &'static str)> {
    if name == "core" || name == "alloc" {
        return None;
    }
    FORBIDDEN.iter().find_map(|&(group, crates)| {
        crates
            .iter()
            .copied()
            .find(|&c| {
                c.ends_with('_')
                    .then(|| name.starts_with(c))
                    .unwrap_or(name == c)
            })
            .map(|c| (group, c))
    })
}

/// The crate of a link input, from an archive member or object named `<crate>-<hash>.…`.
fn object_crate(path: &str) -> Option<&str> {
    let file = path.rsplit('/').next()?;
    let member = file.split_once('(').map_or(file, |(_, m)| m);
    let (name, hash) = member.split_once('-')?;
    let hash = hash.split('.').next()?;
    (hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(name)
}

/// What one forbidden crate holds of a link's live bytes, by what the map can say of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub group: &'static str,
    /// The crate, or the prefix its crates share.
    pub name: &'static str,
    /// Bytes of the symbols the crate defines.
    pub owned: u64,
    /// Bytes of other crates' symbols instantiated over the crate's functions or closures.
    pub inlined: u64,
    /// Bytes of other crates' symbols that name only the crate's types. Not charged.
    pub named: u64,
}

/// The forbidden-object reading of one release link (LLP 1190 C8).
#[derive(Debug, Default, PartialEq)]
pub struct Forbidden {
    /// Each link input of a forbidden crate.
    pub objects: Vec<String>,
    /// Each forbidden crate the live symbols define, are instantiated over or name.
    pub crates: Vec<Held>,
    /// Each sentinel entry point a live symbol reaches.
    pub sentinels: Vec<String>,
    /// Live Rust symbols whose names the gate could not read: how many, their bytes and
    /// the first. An unread name could be any crate's, so it refuses the link.
    pub unread: Option<(usize, u64, String)>,
}

impl Forbidden {
    fn findings_for(&self, group_filter: Option<&str>) -> Vec<String> {
        let keeps = |line: &str, kind: &str| {
            group_filter.is_none_or(|g| {
                line.strip_prefix(kind)
                    .and_then(|rest| rest.strip_prefix(g))
                    .is_some_and(|rest| rest.starts_with(':'))
            })
        };
        let objects = self.objects.iter().filter(|o| keeps(o, "object of "));
        let own = self
            .crates
            .iter()
            .filter(|c| c.owned > 0 && group_filter.is_none_or(|g| c.group == g))
            .map(|c| {
                format!(
                    "contribution of {}: {} holds {} B",
                    c.group, c.name, c.owned
                )
            });
        let inlined = self
            .crates
            .iter()
            .filter(|c| c.inlined > 0 && group_filter.is_none_or(|g| c.group == g))
            .map(|c| {
                format!(
                    "contribution of {}: symbols instantiated over {}'s functions hold {} B",
                    c.group, c.name, c.inlined
                )
            });
        let sentinels = self.sentinels.iter().filter(|s| keeps(s, "sentinel of "));
        let unread = self.unread.iter().map(|(n, b, first)| {
            format!("unread: {n} Rust symbols holding {b} B have names the gate cannot read, the first {first}")
        });
        objects
            .cloned()
            .chain(own)
            .chain(inlined)
            .chain(sentinels.cloned())
            .chain(unread)
            .collect()
    }

    /// What refuses the link, one row a finding; a link that passes has none.
    pub fn findings(&self) -> Vec<String> {
        self.findings_for(None)
    }

    /// Scoped copied-engine findings for `std` Core products (LLP 1237.000 D3): refuses
    /// any `exact_kernel`, `exact_runner`, or `taffy` object/contribution/sentinel plus
    /// unread Rust symbols while allowing `std` and `serde_json`.
    pub fn copied_engine_findings(&self) -> Vec<String> {
        self.findings_for(Some("copied-engine"))
    }

    /// What the link holds that only names a forbidden crate's types: reported beside
    /// the findings, and charged to no one.
    pub fn named_only(&self) -> Vec<String> {
        let named = self.crates.iter().filter(|c| c.named > 0);
        named
            .map(|c| {
                let (group, name, bytes) = (c.group, c.name, c.named);
                format!(
                    "named only, not charged, {group}: symbols naming {name}'s types hold {bytes} B"
                )
            })
            .collect()
    }

    /// The reading as a table: a row a crate, then the totals.
    pub fn table(&self) -> String {
        let mut out = String::with_capacity((self.crates.len() + 2) * 52);
        let _ = writeln!(
            out,
            "{:<16} {:>10} {:>10} {:>10}",
            "crate", "owned", "inlined", "named only"
        );
        let mut total = [0u64; 3];
        for c in &self.crates {
            let _ = writeln!(
                out,
                "{:<16} {:>10} {:>10} {:>10}",
                c.name, c.owned, c.inlined, c.named
            );
            total = [total[0] + c.owned, total[1] + c.inlined, total[2] + c.named];
        }
        let _ = writeln!(
            out,
            "{:<16} {:>10} {:>10} {:>10}",
            "total", total[0], total[1], total[2]
        );
        out
    }
}

/// A legacy-mangled Rust symbol: `__ZN…17h<16 hex digits>E`, with any vendor suffix.
fn legacy_rust(name: &str) -> bool {
    let Some(hash) = name.rfind("17h").and_then(|at| name.get(at + 3..)) else {
        return false;
    };
    let digit = |b: &u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    let digits = hash.bytes().take_while(digit).count();
    let rest = &hash[digits..];
    name.starts_with("__ZN") && digits == 16 && (rest == "E" || rest.starts_with("E."))
}

#[inline]
fn has_bytes(hay: &[u8], needle: &[u8], anchor: usize) -> bool {
    let n = needle.len();
    if hay.len() < n {
        return false;
    }
    let (key, end, mut pos) = (needle[anchor], hay.len() - (n - 1 - anchor), anchor);
    while let Some(rel) = (pos < end)
        .then(|| hay[pos..end].iter().position(|&b| b == key))
        .flatten()
    {
        let start = pos + rel - anchor;
        if &hay[start..start + n] == needle {
            return true;
        }
        pos += rel + 1;
    }
    false
}

/// The forbidden-object gate of LLP 1190 C8 over a release link's map, written before
/// stripping. It charges a forbidden crate with:
///
/// - each link input that is the crate's object or archive member;
/// - the bytes of each live symbol the crate defines: the root of the symbol's path, or of
///   the impl that holds it, read by the mangling's grammar, apart from the crate that
///   instantiated a generic;
/// - the bytes of each other live symbol instantiated over one of the crate's functions
///   or closures, as a generic argument or a self type. This is the evidence of inlining a
///   link map holds: such an instance exists only where that function or closure is used
///   and is its body wherever the optimizer inlined it. The map does not say how many of
///   the symbol's bytes those are, so the whole symbol is charged;
/// - a sentinel entry point reached by a live symbol.
///
/// A symbol of another crate that names only the crate's types (glue for a value, a
/// collection of it, a function merged under such a name) is reported and not charged:
/// its instructions are its own crate's. What the map cannot show is code inlined into a
/// function that is not instantiated over it: that leaves no name, in a symbol that
/// names the crate's types or in one that names nothing of it. A Rust symbol the gate
/// cannot read refuses the link. Dead-stripped symbols are not in the link and are not
/// read.
pub fn forbidden(map: &[u8]) -> Forbidden {
    const ANCHORS: [usize; SENTINELS.len()] = [10, 24, 8, 10, 4];
    let mut out = Forbidden::default();
    let mut held: BTreeMap<(&str, &str), [u64; 3]> = BTreeMap::new();
    let mut reached = [0usize; SENTINELS.len()];
    for (section, raw) in link_map_rows(map) {
        if section == b"Object files:" {
            let path = split_byte(raw, b']').map_or(&[][..], |(_, p)| p.trim_ascii());
            let path = String::from_utf8_lossy(path);
            if let Some((group, name)) = object_crate(&path).and_then(forbidden_crate) {
                out.objects
                    .push(format!("object of {group}: {name} in {path}"));
            }
            continue;
        }
        if section != b"Symbols:" {
            continue;
        }
        let Some((size_b, rest)) = split_byte(raw, b'\t').and_then(|(_, r)| split_byte(r, b'\t'))
        else {
            continue;
        };
        let name_b = split_byte(rest, b']').map_or(rest, |(_, n)| n).trim_ascii();
        if name_b.len() >= 11 {
            for (i, (&(_, frag), &anchor)) in SENTINELS.iter().zip(&ANCHORS).enumerate() {
                reached[i] += usize::from(has_bytes(name_b, frag.as_bytes(), anchor));
            }
        }
        let (is_v0, is_legacy) = (name_b.starts_with(b"__R"), name_b.starts_with(b"__ZN"));
        if !is_v0 && !is_legacy {
            continue;
        }
        let size = hex_u64(size_b).unwrap_or(0);
        let row = String::from_utf8_lossy(name_b);
        let name = row.trim();
        let classified = if is_v0 {
            v0::classify(name, forbidden_crate)
        } else {
            match rust_crate(name) {
                Some(defined) => Some(forbidden_crate(defined).map(|k| (0, k))),
                None if legacy_rust(name) => None,
                None => continue,
            }
        };
        let Some(hit) = classified else {
            let (count, bytes, _) = out.unread.get_or_insert_with(|| (0, 0, name.to_owned()));
            *count += 1;
            *bytes += size;
            continue;
        };
        if let Some((at, key)) = hit {
            held.entry(key).or_insert([0; 3])[at] += size;
        }
    }
    out.crates = held
        .into_iter()
        .map(|((group, name), [owned, inlined, named])| Held {
            group,
            name,
            owned,
            inlined,
            named,
        })
        .collect();
    let reached = reached.iter().zip(SENTINELS).filter(|(&n, _)| n > 0);
    out.sentinels = reached
        .map(|(n, (group, fragment))| {
            format!("sentinel of {group}: {fragment} in {n} live symbols")
        })
        .collect();
    out
}

/// The executable's share of a ledger: everything but its resources.
pub fn executable_bytes(ledger: &Ledger) -> u64 {
    ledger
        .iter()
        .filter(|(group, _)| !group.starts_with(RESOURCE))
        .map(|(_, bytes)| bytes)
        .sum()
}

/// Sum the Swift modules into the Swift ceiling while retaining the raw link attribution.
pub fn components(ledger: &Ledger) -> Ledger {
    let mut groups = Ledger::new();
    for (name, bytes) in ledger {
        let group = if name.starts_with("swift:") {
            "swift"
        } else {
            name
        };
        if let Some(slot) = groups.get_mut(group) {
            *slot += bytes;
        } else {
            groups.insert(group.to_owned(), *bytes);
        }
    }
    groups
}

/// Check coarse ceilings and require the measured groups to account for the whole product.
pub fn check(
    app: &str,
    measured: &Ledger,
    recorded: &Ledger,
    executable: u64,
    bundle: u64,
) -> Vec<String> {
    let mut failures = Vec::new();
    for (name, now) in components(measured) {
        match recorded.get(&name) {
            Some(&ceiling) if now > ceiling => failures.push(format!(
                "{app} {name}: measured {now} bytes exceeds ceiling {ceiling} bytes. Remove bytes."
            )),
            None => failures.push(format!(
                "{app} {name}: unrecorded group of {now} bytes. Attribute it in apple/ledger.toml."
            )),
            _ => {}
        }
    }
    let measured_executable = executable_bytes(measured);
    let measured_bundle = measured.values().sum::<u64>();
    if measured_executable != executable || measured_bundle != bundle {
        failures.push(format!(
            "{app}'s measured groups sum to {measured_executable} and {measured_bundle} bytes, expected {executable} and {bundle}. Fix the attribution."
        ));
    }
    failures
}

/// Read the live names, including non-UTF-8 literals, before the dead-stripped section.
pub fn live_symbols(map: &[u8]) -> Result<Vec<&[u8]>> {
    let mut lines = map.split(|&byte| byte == b'\n');
    if !lines.any(|line| line == b"# Symbols:") {
        return Err("link map lacks live symbols. Rebuild the device product.".into());
    }
    let mut names = Vec::with_capacity(map.len() / 96);
    for line in lines
        .filter(|line| !line.iter().all(u8::is_ascii_whitespace))
        .skip_while(|line| line.starts_with(b"# Address"))
        .take_while(|line| !line.starts_with(b"# "))
    {
        let name = line
            .splitn(3, |&byte| byte == b'\t')
            .nth(2)
            .filter(|field| field.starts_with(b"["))
            .and_then(|field| {
                let close = field.iter().position(|&byte| byte == b']')?;
                field[close + 1..].strip_prefix(b" ")
            })
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                format!(
                    "invalid live symbol row: {:?}. Rebuild the device product.",
                    String::from_utf8_lossy(line)
                )
            })?;
        names.push(name);
    }
    if names.is_empty() {
        return Err("link map has no live symbols. Rebuild the device product.".into());
    }
    Ok(names)
}

pub fn product_link_map(product: &crate::build::Product) -> Result<Vec<u8>> {
    let directory = product
        .bundle
        .parent()
        .ok_or("product has no build directory")?;
    let path = directory.join("link.map");
    fs::read(&path)
        .map_err(|error| format!("read {}: {error}; rebuild the product", path.display()).into())
}

#[cfg(test)]
#[path = "ledger_tests.rs"]
mod tests;
