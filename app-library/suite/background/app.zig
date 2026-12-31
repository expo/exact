//! Zig gap stub for `background` (LLP 1279 D1, step 5).
const exact = @import("exact_app");

pub const exact_sources = .{"scheduleWork", "readWork", "cancelWork", "bgTick"};

pub const App = struct {
    pub fn scheduleWork(_: *App, call: *exact.Call) void {
        call.fail("E_UNSUPPORTED", "background gap in Zig");
    }
    pub fn readWork(_: *App, call: *exact.Call) void {
        call.fail("E_UNSUPPORTED", "background gap in Zig");
    }
    pub fn cancelWork(_: *App, call: *exact.Call) void {
        call.fail("E_UNSUPPORTED", "background gap in Zig");
    }
    pub fn bgTick(_: *App, call: *exact.Call) void {
        call.fail("E_UNSUPPORTED", "background gap in Zig");
    }
};
