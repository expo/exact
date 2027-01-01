//! Exports eligible for a test's stream fixture. A module declares its streams
//! in Contract. An app entry declares them in its source language.

use crate::{code_text, direct, direct_kotlin, direct_swift, Language};
use std::{collections::BTreeSet, fs, path::Path};

pub fn app_streams(app: &Path) -> Result<BTreeSet<String>, String> {
    let mut streams = BTreeSet::new();
    for lang in Language::ALL {
        let entry = app.join(lang.file_name());
        if !entry.is_file() {
            continue;
        }
        let text = fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
        if lang == Language::Rust {
            streams.extend(
                direct::parse_export_header(&text)?
                    .stream_sources
                    .into_keys(),
            );
            continue;
        }
        let files = code_text::library_code(&entry, lang);
        let code = files
            .iter()
            .filter(|f| f.language == lang)
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        match lang {
            Language::Swift => {
                let decl = direct_swift::parse_swift_export_header(&text)?;
                streams.extend(
                    direct_swift::detect_swift_stream_sources(
                        &code,
                        decl.app_type.as_deref(),
                        &decl.sources,
                    )
                    .into_keys(),
                );
            }
            Language::Kotlin => {
                let mut decl = direct_kotlin::parse_kotlin_export_header(&text)?;
                direct_kotlin::detect_kotlin_stream_sources(&code, &mut decl);
                streams.extend(decl.stream_sources.into_keys());
            }
            _ => streams.extend(
                lang.sources_in(&text)?
                    .into_iter()
                    .filter(|name| opens_stream(lang, &code, name)),
            ),
        }
    }
    Ok(streams)
}

// The low-level bindings open the stream in the body of the exported function.
// Count only that function's opener, even if a read and a stream share a file.
fn opens_stream(lang: Language, code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(offset, _)| {
        if offset > 0 && code_text::is_ident_byte(code.as_bytes()[offset - 1]) {
            return false;
        }
        let Some(args) = code[offset + name.len()..].trim_start().strip_prefix('(') else {
            return false;
        };
        let Some((params, tail)) = args.split_once(')') else {
            return false;
        };
        if lang == Language::Cpp
            && params
                .split_whitespace()
                .collect::<String>()
                .contains("Stream<")
        {
            return true;
        }
        if lang == Language::Laser {
            return tail
                .lines()
                .skip(1)
                .take_while(|s| s.is_empty() || s.starts_with(char::is_whitespace))
                .any(|s| s.contains("stream_open_"));
        }
        let Some((head, body)) = tail.split_once('{') else {
            return false;
        };
        if head.contains([';', '}']) {
            return false;
        }
        let body = if lang == Language::Blood && head.contains("needs") {
            let Some((_, body)) = body.split_once('{') else {
                return false;
            };
            body
        } else {
            body
        };
        let mut depth = 1;
        for (i, c) in body.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => continue,
            }
            if depth == 0 {
                let body = &body[..i];
                return match lang {
                    Language::Zig => body.contains(".stream.open"),
                    Language::Blood => body.contains(".stream_open_"),
                    _ => body.contains("exact_stream_open"),
                };
            }
        }
        false
    })
}
