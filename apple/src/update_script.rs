use exact_js_ibex::IbexAppCarrier;
use exact_plan::Plan;

fn staged_plan(bytes: &[u8]) -> Result<Plan, String> {
    #[cfg(exact_update_collection)]
    {
        use exact_plan::collection::{Admission, CollectionPlan};
        CollectionPlan::decode_with_account(bytes, Admission::Open, CollectionPlan::decode_extended)
            .map(CollectionPlan::into_plan)
            .map_err(|e| e.to_string())
    }
    #[cfg(not(exact_update_collection))]
    Plan::decode(bytes).map_err(|e| e.to_string())
}

/// Verify callable exports without invoking a source. Only the installed app
/// supplies the space-separated list of names answered by its compiled code.
///
/// # Safety
/// Each nonempty input is readable for its stated length. The caller provides
/// a zeroed error buffer writable for `capacity` bytes.
#[no_mangle]
pub unsafe extern "C" fn exact_ibex_update_loads(
    plan: *const u8,
    plan_len: usize,
    ibc: *const u8,
    len: usize,
    native: *const u8,
    native_len: usize,
    error: *mut u8,
    capacity: usize,
) -> bool {
    if plan.is_null()
        || plan_len == 0
        || ibc.is_null()
        || len == 0
        || error.is_null()
        || (native_len != 0 && native.is_null())
    {
        return false;
    }
    let check = || {
        let plan = staged_plan(std::slice::from_raw_parts(plan, plan_len))?;
        let bytes = std::slice::from_raw_parts(ibc, len);
        let mut compiled = Vec::new();
        if native_len != 0 {
            let names = std::str::from_utf8(std::slice::from_raw_parts(native, native_len))
                .map_err(|e| e.to_string())?;
            let names = names
                .split_ascii_whitespace()
                .collect::<std::collections::BTreeSet<_>>();
            compiled.extend(
                plan.app_sources()
                    .map(|row| plan.str(row.name))
                    .filter(|name| names.contains(name))
                    .map(String::from),
            );
        }
        IbexAppCarrier::verify_update_pair::<
            {
                cfg!(any(
                    exact_update_http,
                    all(not(exact_update_collection), exact_app_http)
                ))
            },
            { cfg!(exact_app_secrets) },
            { cfg!(exact_app_direct) },
        >(plan, bytes, &compiled)
    };
    let Err(why) = check() else { return true };
    std::ptr::copy_nonoverlapping(why.as_ptr(), error, capacity.min(why.len()));
    false
}
