//! Zig gap stub for `secrets` (LLP 1279 D1, step 5).
const exact = @import("exact_app");

pub const exact_sources = .{"secretOp"};

pub const App = struct {
    pub fn secretOp(_: *App, call: *exact.Call, _: []const u8) void {
        call.fail("E_UNSUPPORTED", "secrets gap in Zig");
    }
};
