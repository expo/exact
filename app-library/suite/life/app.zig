//! Zig gap stub for `life` (LLP 1279 D1, step 5).
const exact = @import("exact_app");

pub const exact_sources = .{"lifeStatus", "probeBgTask"};

pub const App = struct {
    pub fn lifeStatus(_: *App, call: *exact.Call) void {
        call.fail("E_UNSUPPORTED", "life gap in Zig");
    }
    pub fn probeBgTask(_: *App, call: *exact.Call) void {
        call.fail("E_UNSUPPORTED", "life gap in Zig");
    }
};
