//! JavaScript option reader for `exactBodyFrom` (LLP 1185.002 D4). Only [`read`] leads to
//! [`Upload::new`], so a host whose transport does not name it links no file-upload code (P9).
use crate::capsec::{carrier_error_js, js_str};
use exact_grants::{AppFilePart, HttpMethod};
use exact_service_http::upload::Upload;
use ibex_value::Value;
use ibex_vm::object::get_prop_result;
use ibex_vm::Vm;
use std::borrow::Cow;

/// Reads the option of a call that has one, given the call's method.
pub type Read = fn(&mut Vm, Value, &str) -> Result<Upload, Value>;

/// The [`Read`] of a transport that sends files. It reads the option's fields once.
pub fn read(vm: &mut Vm, option: Value, method: &str) -> Result<Upload, Value> {
    if let Some(HttpMethod::Get | HttpMethod::Head) = HttpMethod::parse(method) {
        return Err(vm.make_type_error("fetch: a GET or HEAD request cannot have a body"));
    }
    let part = file_part(vm, option)?;
    Upload::new(part).map_err(|refused| carrier_error_js(vm, refused))
}

fn file_part(vm: &mut Vm, option: Value) -> Result<AppFilePart, Value> {
    if let Some(path) = js_str(vm, option) {
        return Ok(AppFilePart::whole(path));
    }
    let expected = "exactBodyFrom must be an app:/ path or { path, start, end }";
    if !option.is_object() {
        return Err(vm.make_type_error(expected));
    }
    let mut scope = vm.root_scope();
    let option = scope.root(option).index();
    let vm = scope.vm();
    let field = |vm: &mut Vm, name: &str| {
        let atom = vm.roots.atoms.intern(name);
        get_prop_result(vm, vm.root_at(option), atom, None)
    };
    let path = field(vm, "path")?;
    let Some(path) = js_str(vm, path).map(Cow::into_owned) else {
        return Err(vm.make_type_error(expected));
    };
    let start = field(vm, "start")?;
    let start = byte_offset(vm, "start", start)?.unwrap_or(0);
    let end = field(vm, "end")?;
    let end = byte_offset(vm, "end", end)?;
    Ok(AppFilePart { path, start, end })
}

fn byte_offset(vm: &mut Vm, name: &str, value: Value) -> Result<Option<u64>, Value> {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    if value.is_undefined() {
        return Ok(None);
    }
    match value.as_f64() {
        Some(n) if n.fract() == 0.0 && (0.0..=MAX_SAFE_INTEGER).contains(&n) => Ok(Some(n as u64)),
        _ => {
            let shown = crate::one_line(&vm.inspect_thrown(value).summary);
            Err(vm.make_type_error(&format!(
                "exactBodyFrom: {name} must be a whole number of bytes, not {shown}"
            )))
        }
    }
}
