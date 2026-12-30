use exact_apple_tool::{build::Product, ledger, Result};

pub fn check(product: &Product, expected: bool) -> Result<()> {
    let map = ledger::product_link_map(product)?;
    let mut delegate = false;
    let mut installer = false;
    let mut transport = false;
    for symbol in ledger::live_symbols(&map)? {
        let name = String::from_utf8_lossy(symbol);
        if !expected {
            assert!(
                !name.contains("HttpCalls") && !name.contains("PendingHop"),
                "HTTP cancellation linked into plain worker: {name}"
            );
        }
        delegate |= name.contains("HttpHop");
        installer |= name.contains("exact_http_sender_install");
        // The compiler can share std channel receivers across message types.
        // Their generic arguments can name the transport even in a plain worker.
        transport |= name.contains("11url_session")
            && ledger::rust_crate(&name) == Some("exact_apple_session");
    }
    assert_eq!(delegate, expected, "Swift HTTP delegate");
    assert_eq!(installer, expected, "HTTP sender installer");
    assert_eq!(transport, expected, "Rust URLSession transport");
    Ok(())
}

/// Checks whether the product's link map contains live symbols or objects from the JavaScript
/// engine (`exact_js_ibex`, `exact_js_api`, `ibex_*`, or the Swift/C carrier hooks).
#[allow(dead_code)]
pub fn check_js_engine(product: &Product, expected: bool) -> Result<()> {
    let map = ledger::product_link_map(product)?;
    check_js_engine_map(&map, expected)
}

#[allow(dead_code)]
pub fn check_js_engine_map(map: &[u8], expected: bool) -> Result<()> {
    let mut linked = false;
    let mut in_objects = false;
    for line in map.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if let Some(header) = line.strip_prefix(b"# ") {
            if header.ends_with(b":") {
                in_objects = header == b"Object files:";
            }
            continue;
        }
        if !in_objects {
            continue;
        }
        let Some(close) = line.iter().position(|&b| b == b']') else {
            continue;
        };
        let path = String::from_utf8_lossy(line[close + 1..].trim_ascii());
        let file = path.rsplit('/').next().unwrap_or(&path);
        let member = file.split_once('(').map_or(file, |(_, m)| m);
        if member.starts_with("exact_js_ibex-")
            || member.starts_with("exact_js_api-")
            || member.starts_with("ibex_")
        {
            if !expected {
                panic!("JavaScript engine object linked into engine-free product: {path}");
            }
            linked = true;
        }
    }
    for symbol in ledger::live_symbols(map)? {
        let name = String::from_utf8_lossy(symbol);
        let crate_name = ledger::rust_crate(&name);
        let engine = matches!(crate_name, Some("exact_js_ibex" | "exact_js_api"))
            || crate_name.is_some_and(|c| c.starts_with("ibex_"))
            || name.contains("IbexCarrier")
            || name.contains("IbexAppCarrier")
            || name.contains("exact_ibex_");
        if engine {
            if !expected {
                panic!("JavaScript engine symbol linked into engine-free product: {name}");
            }
            linked = true;
        }
    }
    assert_eq!(linked, expected, "JavaScript engine in link map");
    Ok(())
}
