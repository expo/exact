//! Zig gap stub for `files` (LLP 1279 D1, step 5).
const exact = @import("exact_app");

pub const exact_sources = .{"fileOp"};

pub const App = struct {
    pub fn fileOp(_: *App, call: *exact.Call, _: []const u8) void {
        call.fail("E_UNSUPPORTED", "files gap in Zig");
    }
};
