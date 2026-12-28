pub const PACKAGE_ID: &str = "@exact/device";
pub const CORE: &str = "core";
pub const CHANGES: &str = "networkChanges";
pub const CALLS: &[&str] = &["getInfo", "getNetwork", CHANGES];
/// How earlier processes ended. Its slice needs no permission and no network monitor.
pub const EXITS: &str = "exits";
pub const EXIT_REASONS: &str = "exitReasons";
