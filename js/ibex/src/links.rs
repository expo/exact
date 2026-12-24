//! Native prelude selection for a fixed app module. A host that accepts
//! replacement bytecode keeps the full prelude.

use exact_plan::code_links::{NO_DIGEST, NO_STATELESS_PROFILE, NO_URL};
use ibex_bc::decode::{decode_inst, DecodedOp};
use ibex_bc::verify_module_header;

/// Return the native prelude selection to append to the product's core links.
/// A missing or undecodable program cannot prove a binding unreachable.
pub fn for_module(ibc: &[u8]) -> String {
    let mut links = String::new();
    if let Some((url, digest)) = bindings(ibc) {
        if !url {
            links.push_str(NO_URL);
        }
        if !digest {
            links.push_str(NO_DIGEST);
        }
        if !ibc.starts_with(exact_js_api::CompiledModule::STATELESS_PROFILE) {
            links.push_str(NO_STATELESS_PROFILE);
        }
    }
    links
}

fn bindings(ibc: &[u8]) -> Option<(bool, bool)> {
    let module = crate::verified_module(ibc).ok()?;
    let view = verify_module_header(module.ibc).ok()?;
    let crypto = module.grants.crypto_random;
    let mut url = false;
    let mut digest = false;
    for i in 0..view.header.num_strings {
        match view.string_entry(i)?.raw {
            b"URL" | b"URLSearchParams" => url = true,
            // Admission requires a direct call with a static member name (LLP 1192 D3).
            b"digest" => digest = true,
            b"globalThis" => return Some((true, crypto)),
            _ => {}
        }
    }
    if url && (digest || !crypto) {
        return Some((true, crypto));
    }
    // The compiler lowers globalThis directly to LoadGlobal. An alias can
    // carry it anywhere, including to a computed property read in a closure.
    for i in 0..view.header.num_functions {
        let code = view.function_code(&view.function_meta(i)?)?;
        let mut pc = 0;
        while pc < code.len() {
            let inst = decode_inst(code, pc).ok()?;
            if matches!(inst.op, DecodedOp::LoadGlobal(_)) {
                return Some((true, crypto));
            }
            pc += inst.len;
        }
    }
    Some((url, crypto && digest))
}
