//! Zig gap stub for `timers` (LLP 1279 D1, step 5).
const exact = @import("exact_app");

pub const exact_sources = .{"waitFor", "raceTimeout", "checkClock"};

pub const App = struct {
    pub fn waitFor(_: *App, call: *exact.Call, _: f64) void {
        call.fail("E_UNSUPPORTED", "timers gap in Zig");
    }
    pub fn raceTimeout(_: *App, call: *exact.Call) void {
        call.fail("E_UNSUPPORTED", "timers gap in Zig");
    }
    pub fn checkClock(_: *App, call: *exact.Call) void {
        call.fail("E_UNSUPPORTED", "timers gap in Zig");
    }
};
