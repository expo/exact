//! JavaScript option reader for `exactBodyTo` (LLP 1185.002 D4). Only [`read`] leads to
//! [`Download::new`], so a host whose transport does not name it links no file-reply code (P9).
use crate::capsec::{carrier_error_js, js_str};
use exact_grants::HttpMethod;
use exact_service_http::download::Download;
use ibex_value::Value;
use ibex_vm::Vm;
use std::borrow::Cow;

/// Reads the option of a call that has one, given the call's method.
pub type Read = fn(&mut Vm, Value, &str) -> Result<Download, Value>;

/// The [`Read`] of a transport that writes files.
pub fn read(vm: &mut Vm, option: Value, method: &str) -> Result<Download, Value> {
    if HttpMethod::parse(method) == Some(HttpMethod::Head) {
        return Err(vm.make_type_error("exactBodyTo: a HEAD reply has no body to write"));
    }
    let Some(path) = js_str(vm, option).map(Cow::into_owned) else {
        return Err(vm.make_type_error("exactBodyTo must be an app:/ path"));
    };
    Download::new(path).map_err(|refused| carrier_error_js(vm, refused))
}
