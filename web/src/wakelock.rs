//! A visible page shares one screen wake lock across its displayed holders (LLP 1172.008.001 D2).

use crate::{projection::props, scroll_start::BoxScript};
use exact_kernel_style::PropId;

pub(crate) const ATTRIBUTE: &str = "data-exact-wakelock";

pub(crate) const SCRIPT: BoxScript = BoxScript {
    attribute: ATTRIBUTE,
    source: include_str!("wakelock.js"),
    holds: |plan, site, _| {
        props::has_prop(plan, site, PropId::Wakelock)
            && props::direct(plan, site, PropId::Wakelock) != Some("none")
    },
    added: "",
    ended: "document.removeEventListener('visibilitychange',settle);\
            document.removeEventListener('fullscreenchange',settle);\
            root.removeEventListener('toggle',settle,true);\
            window.removeEventListener('resize',settle);changes.disconnect();release();",
};
