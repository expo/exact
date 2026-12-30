//! Zig 0.15.2 SDK and runtime for compiled app code beside `app.contract` (LLP 1279 D1, D4, D6).
//! Uses Zig's explicit-state, allocator, and typed-callback idiom (without `async`).
//! Compiles natively (macOS, iOS, Android, hostless) and to freestanding wasm32 with zero imports
//! beyond `exact.read` and `exact.wake`.

const std = @import("std");
const builtin = @import("builtin");

pub const json = @import("exact_json.zig");
pub const slab = @import("exact_slab.zig");

pub const Rows = slab.Rows;
pub const TableBuilder = slab.TableBuilder;

// --- ABI constants (matching app-library/tables/capabilities.toml) ---
pub const LIBRARY_VERSION: u32 = 1;
pub const SESSION: u64 = 0;
pub const LIMIT_RECORDS: usize = 4096;
pub const LIMIT_BYTES: usize = 16 * 1024 * 1024;

pub const EXPORT_SOURCE: f64 = 1;
pub const EXPORT_FUNCTION: f64 = 2;

pub const EV_OPENED: i32 = 1;
pub const EV_CALL: i32 = 2;
pub const EV_DROPPED: i32 = 3;
pub const EV_REPLY: i32 = 4;
pub const EV_REPLY_FAILED: i32 = 5;
pub const EV_KEPT: i32 = 6;

pub const WORK_ANSWER: f64 = 1;
pub const WORK_FAIL: f64 = 2;
pub const WORK_SEND: f64 = 3;
pub const WORK_KEEP: f64 = 4;
pub const WORK_RELEASE: f64 = 5;
pub const WORK_AGAIN: f64 = 6;
pub const WORK_REOPEN: f64 = 7;

// --- C ABI structs matching app-library/abi/include/exact_library.h ---
pub const Bytes = extern struct {
    data: ?[*]const u8,
    length: usize,

    pub fn slice(self: Bytes) []const u8 {
        if (self.length == 0) return &.{};
        return self.data.?[0..self.length];
    }
};

pub const View = extern struct {
    handle: u64,
    bytes: Bytes,
};

pub const Batch = extern struct {
    records: Bytes,
    views: ?[*]const View,
    view_count: usize,
};

pub const Host = extern struct {
    opening: u64,
    context: ?*anyopaque,
    wake: ?*const fn (?*anyopaque, u64) callconv(.c) void,
};

pub const Platform = extern struct {
    java_vm: ?*anyopaque,
    class_loader: ?*anyopaque,
};

pub const DirectArg = extern union {
    view: View,
    bytes: Bytes,
    number: f64,
    boolean: u8,
};

pub const DirectFn = *const fn (?[*]const DirectArg, ?*anyopaque) callconv(.c) i32;

pub const Library = extern struct {
    version: u32,
    size: u32,
    exports: Bytes,
    functions: ?[*]const ?*const anyopaque,
    function_count: usize,
    open: *const fn (?*const Host) callconv(.c) ?*anyopaque,
    turn: *const fn (?*anyopaque, ?*const Batch, ?*Batch) callconv(.c) i32,
    release: *const fn (?*anyopaque) callconv(.c) void,
    close: *const fn (?*anyopaque) callconv(.c) void,
    drop_view: ?*const fn (u64) callconv(.c) void = null,
};

// --- Native libc-backed allocator (no Zig sysroot needed on macOS/iOS/Android) & wasm_allocator ---
const is_wasm = builtin.cpu.arch == .wasm32;

const wasm_imports = if (is_wasm) struct {
    extern "exact" fn read(handle: u64, from: usize, length: usize, into: [*]u8) i32;
    extern "exact" fn wake(opening: u64) void;
} else struct {};

const c_alloc_impl = if (!is_wasm) struct {
    extern fn malloc(n: usize) callconv(.c) ?*anyopaque;
    extern fn free(p: ?*anyopaque) callconv(.c) void;

    fn allocFn(_: *anyopaque, len: usize, alignment: std.mem.Alignment, _: usize) ?[*]u8 {
        const align_bytes = @max(alignment.toByteUnits(), @sizeOf(usize));
        const total = std.math.add(usize, len, align_bytes + @sizeOf(usize)) catch return null;
        const raw = malloc(total) orelse return null;
        const base = @intFromPtr(raw);
        const aligned = (base + @sizeOf(usize) + align_bytes - 1) & ~(align_bytes - 1);
        const header: *usize = @ptrFromInt(aligned - @sizeOf(usize));
        header.* = base;
        return @ptrFromInt(aligned);
    }
    fn resizeFn(_: *anyopaque, _: []u8, _: std.mem.Alignment, _: usize, _: usize) bool {
        return false;
    }
    fn remapFn(_: *anyopaque, _: []u8, _: std.mem.Alignment, _: usize, _: usize) ?[*]u8 {
        return null;
    }
    fn freeFn(_: *anyopaque, buf: []u8, _: std.mem.Alignment, _: usize) void {
        const aligned = @intFromPtr(buf.ptr);
        const header: *usize = @ptrFromInt(aligned - @sizeOf(usize));
        free(@ptrFromInt(header.*));
    }

    const vtable: std.mem.Allocator.VTable = .{
        .alloc = allocFn,
        .resize = resizeFn,
        .remap = remapFn,
        .free = freeFn,
    };
} else struct {};

pub const allocator: std.mem.Allocator = if (is_wasm)
    std.heap.wasm_allocator
else
    .{ .ptr = undefined, .vtable = &c_alloc_impl.vtable };

fn wasmWakeTrampoline(_: ?*anyopaque, opening: u64) callconv(.c) void {
    if (is_wasm) wasm_imports.wake(opening);
}

fn readViewBytes(alloc: std.mem.Allocator, v: View) ![]const u8 {
    if (v.bytes.length == 0) return &.{};
    if (is_wasm) {
        const buf = try alloc.alloc(u8, v.bytes.length);
        if (wasm_imports.read(v.handle, 0, v.bytes.length, buf.ptr) != 0) {
            alloc.free(buf);
            return error.ViewReadFailed;
        }
        return buf;
    } else {
        return v.bytes.slice();
    }
}

// --- Public SDK types: Header, HttpReply, HttpRequest, Table(T), Kept(T), Call, Runtime ---
pub const Header = struct {
    name: []const u8,
    value: []const u8,
};

pub const HttpReply = struct {
    ok: bool,
    status: u16,
    headers: []const Header,
    body: []const u8,
    err_msg: []const u8,

    pub fn header(self: HttpReply, name: []const u8) ?[]const u8 {
        for (self.headers) |h| {
            if (std.ascii.eqlIgnoreCase(h.name, name)) return h.value;
        }
        return null;
    }

    pub fn jsonDecode(self: HttpReply, comptime T: type, alloc: std.mem.Allocator) json.Result(T) {
        return json.decode(T, alloc, self.body);
    }
};

pub const HttpCb = *const fn (*Call, HttpReply, ?*anyopaque) void;
pub const SpawnHttpCb = *const fn (*Runtime, HttpReply, ?*anyopaque) void;
pub const DropCb = *const fn (?*anyopaque) void;
pub const KeptCb = *const fn (*Call, ?*KeptHandle, ?*anyopaque) void;

pub const HttpRequest = struct {
    method: []const u8,
    url: []const u8,
    headers: std.ArrayList(Header) = .empty,
    owned_headers: std.ArrayList([]u8) = .empty,
    body_bytes: ?[]const u8 = null,
    body_owned: bool = false,
    has_timeout: bool = false,
    timeout_ms: u64 = 0,
    build_err: ?[]const u8 = null,
    alloc: std.mem.Allocator = allocator,

    pub fn deinit(self: *HttpRequest) void {
        self.headers.deinit(self.alloc);
        for (self.owned_headers.items) |s| self.alloc.free(s);
        self.owned_headers.deinit(self.alloc);
        if (self.body_owned) {
            if (self.body_bytes) |b| self.alloc.free(b);
            self.body_bytes = null;
            self.body_owned = false;
        }
    }

    pub fn header(self: *HttpRequest, name: []const u8, value: []const u8) *HttpRequest {
        self.headers.append(self.alloc, .{ .name = name, .value = value }) catch {
            self.build_err = "out of memory";
        };
        return self;
    }

    pub fn bearer(self: *HttpRequest, token: []const u8) *HttpRequest {
        const v = std.fmt.allocPrint(self.alloc, "Bearer {s}", .{token}) catch {
            self.build_err = "out of memory";
            return self;
        };
        self.owned_headers.append(self.alloc, v) catch {
            self.alloc.free(v);
            self.build_err = "out of memory";
            return self;
        };
        return self.header("Authorization", v);
    }

    pub fn body(self: *HttpRequest, bytes: []const u8) *HttpRequest {
        if (self.body_owned) {
            if (self.body_bytes) |b| self.alloc.free(b);
            self.body_owned = false;
        }
        self.body_bytes = bytes;
        return self;
    }

    pub fn jsonBody(self: *HttpRequest, val: anytype) *HttpRequest {
        switch (json.encode(self.alloc, val)) {
            .ok => |encoded| {
                if (self.body_owned) {
                    if (self.body_bytes) |b| self.alloc.free(b);
                }
                self.body_bytes = encoded;
                self.body_owned = true;
                var has_ct = false;
                for (self.headers.items) |h| {
                    if (std.ascii.eqlIgnoreCase(h.name, "content-type")) {
                        has_ct = true;
                        break;
                    }
                }
                if (!has_ct) _ = self.header("Content-Type", "application/json");
            },
            .err => |e| self.build_err = e.message,
        }
        return self;
    }

    pub fn timeoutMs(self: *HttpRequest, ms: u64) *HttpRequest {
        self.has_timeout = true;
        self.timeout_ms = if (ms > 0) ms else 1;
        return self;
    }

    pub fn noTimeout(self: *HttpRequest) *HttpRequest {
        self.has_timeout = true;
        self.timeout_ms = 0;
        return self;
    }

    pub fn send(
        self: *HttpRequest,
        call: *Call,
        ctx: ?*anyopaque,
        on_reply: HttpCb,
        on_drop: ?DropCb,
    ) void {
        defer self.deinit();
        if (self.build_err) |msg| {
            on_reply(call, .{
                .ok = false,
                .status = 0,
                .headers = &.{},
                .body = &.{},
                .err_msg = msg,
            }, ctx);
            return;
        }
        call.rt.queueHttp(call.id, self, on_reply, null, on_drop, ctx);
    }

    pub fn spawn(
        self: *HttpRequest,
        rt: *Runtime,
        ctx: ?*anyopaque,
        on_reply: SpawnHttpCb,
        on_drop: ?DropCb,
    ) void {
        defer self.deinit();
        if (self.build_err) |msg| {
            on_reply(rt, .{
                .ok = false,
                .status = 0,
                .headers = &.{},
                .body = &.{},
                .err_msg = msg,
            }, ctx);
            return;
        }
        rt.queueHttp(SESSION, self, null, on_reply, on_drop, ctx);
    }
};

pub const http = struct {
    pub fn request(method: []const u8, url: []const u8) HttpRequest {
        return .{ .method = method, .url = url };
    }
    pub fn get(url: []const u8) HttpRequest {
        return request("GET", url);
    }
    pub fn post(url: []const u8) HttpRequest {
        return request("POST", url);
    }
    pub fn put(url: []const u8) HttpRequest {
        return request("PUT", url);
    }
    pub fn patch(url: []const u8) HttpRequest {
        return request("PATCH", url);
    }
    pub fn del(url: []const u8) HttpRequest {
        return request("DELETE", url);
    }
};

pub const KeptHandle = struct {
    rt: *Runtime,
    handle: u64,
    bytes: []const u8,
    wasm_owned: bool,
    refs: usize,

    pub fn retain(self: *KeptHandle) *KeptHandle {
        self.refs += 1;
        return self;
    }

    pub fn release(self: *KeptHandle) void {
        if (self.refs <= 1) {
            self.rt.release_handles.append(allocator, self.handle) catch @trap();
            if (self.wasm_owned and self.bytes.len > 0) allocator.free(self.bytes);
            if (!self.rt.turning) {
                if (self.rt.host.wake) |w| w(self.rt.host.context, self.rt.host.opening);
            }
            allocator.destroy(self);
        } else {
            self.refs -= 1;
        }
    }
};

pub fn Kept(comptime T: type) type {
    return struct {
        const Self = @This();
        raw: *KeptHandle,

        pub fn rows(self: Self) !Rows(T) {
            return Rows(T).open(self.raw.bytes);
        }
        pub fn retain(self: Self) Self {
            return .{ .raw = self.raw.retain() };
        }
        pub fn release(self: Self) void {
            self.raw.release();
        }
    };
}

pub fn Table(comptime T: type) type {
    return struct {
        const Self = @This();
        rt: *Runtime,
        turn_seq: u64,
        view: View,

        pub fn open(self: Self) !Rows(T) {
            if (self.turn_seq != self.rt.turn_seq) return error.TableExpired;
            const bytes = try readViewBytes(self.rt.turn_arena.allocator(), self.view);
            return Rows(T).open(bytes);
        }

        pub fn toSlice(self: Self, alloc: std.mem.Allocator) ![]T {
            const r = try self.open();
            return r.toSlice(alloc);
        }

        pub fn keep(
            self: Self,
            call: *Call,
            ctx: ?*anyopaque,
            on_kept: *const fn (*Call, ?Kept(T), ?*anyopaque) void,
            on_drop: ?DropCb,
        ) void {
            if (self.turn_seq != call.rt.turn_seq) {
                on_kept(call, null, ctx);
                return;
            }
            const Wrap = struct {
                inner_ctx: ?*anyopaque,
                cb: *const fn (*Call, ?Kept(T), ?*anyopaque) void,
                drop_cb: ?DropCb,

                fn tramp(c: *Call, h: ?*KeptHandle, raw: ?*anyopaque) void {
                    const w: *@This() = @ptrCast(@alignCast(raw.?));
                    const cb = w.cb;
                    const ic = w.inner_ctx;
                    allocator.destroy(w);
                    cb(c, if (h) |kh| Kept(T){ .raw = kh } else null, ic);
                }
                fn dropTramp(raw: ?*anyopaque) void {
                    const w: *@This() = @ptrCast(@alignCast(raw.?));
                    const dc = w.drop_cb;
                    const ic = w.inner_ctx;
                    allocator.destroy(w);
                    if (dc) |f| f(ic);
                }
            };
            const w = allocator.create(Wrap) catch @trap();
            w.* = .{ .inner_ctx = ctx, .cb = on_kept, .drop_cb = on_drop };
            call.rt.queueKeep(call.id, self.view, Wrap.tramp, Wrap.dropTramp, w);
        }
    };
}

const DropHook = struct {
    fn_ptr: DropCb,
    ctx: ?*anyopaque,
};

pub const Call = struct {
    id: u64,
    rt: *Runtime,
    answered: bool = false,
    drops: std.ArrayList(DropHook) = .empty,

    pub fn runtime(self: *Call) *Runtime {
        return self.rt;
    }

    pub fn turnAllocator(self: *Call) std.mem.Allocator {
        return self.rt.turn_arena.allocator();
    }

    pub fn onDrop(self: *Call, ctx: ?*anyopaque, cb: DropCb) void {
        self.drops.append(allocator, .{ .fn_ptr = cb, .ctx = ctx }) catch @trap();
    }

    pub fn answer(self: *Call, val: anytype) void {
        if (self.answered) return;
        self.answered = true;
        var buf: std.ArrayList(u8) = .empty;
        var w = slab.ValWriter{ .buf = &buf, .alloc = allocator };
        w.listHeader(3) catch @trap();
        w.f64Val(WORK_ANSWER) catch @trap();
        w.f64Val(@floatFromInt(self.id)) catch @trap();
        slab.writeValue(&w, val) catch @trap();
        self.rt.pushWork(.{ .call_id = self.id, .record = buf });
        self.rt.unlinkCall(self.id, false);
    }

    pub fn fail(self: *Call, code: []const u8, message: []const u8) void {
        if (self.answered) return;
        self.answered = true;
        var buf: std.ArrayList(u8) = .empty;
        var w = slab.ValWriter{ .buf = &buf, .alloc = allocator };
        w.listHeader(4) catch @trap();
        w.f64Val(WORK_FAIL) catch @trap();
        w.f64Val(@floatFromInt(self.id)) catch @trap();
        w.textVal(code) catch @trap();
        w.textVal(message) catch @trap();
        self.rt.pushWork(.{ .call_id = self.id, .record = buf });
        self.rt.unlinkCall(self.id, false);
    }
};

const PendingReq = struct {
    call_id: u64,
    req_id: u64,
    on_call_reply: ?HttpCb,
    on_spawn_reply: ?SpawnHttpCb,
    on_drop: ?DropCb,
    ctx: ?*anyopaque,
};

const PendingKeep = struct {
    call_id: u64,
    view: View,
    on_kept: KeptCb,
    on_drop: ?DropCb,
    ctx: ?*anyopaque,
};

const WorkItem = struct {
    call_id: u64,
    record: std.ArrayList(u8),
    body: ?[]u8 = null,
    is_send: bool = false,
    has_timeout: bool = false,
    timeout_ms: u64 = 0,
};

pub const DispatchFn = *const fn (*Runtime, *Call, []const u8, *slab.ValReader, []const View) bool;
pub const AppOpenFn = *const fn (*Runtime) ?*anyopaque;
pub const AppCloseFn = *const fn (?*anyopaque, std.mem.Allocator) void;

pub const Hooks = struct {
    app_open: ?AppOpenFn = null,
    app_close: ?AppCloseFn = null,
    dispatch: ?DispatchFn = null,
};

pub const Runtime = struct {
    host: Host,
    hooks: Hooks,
    app_ptr: ?*anyopaque = null,
    after_failure: bool = false,
    reopen_flag: bool = false,
    turning: bool = false,
    turn_seq: u64 = 0,
    next_req: u64 = 1,
    calls: std.ArrayList(*Call) = .empty,
    reqs: std.ArrayList(PendingReq) = .empty,
    keeps: std.ArrayList(PendingKeep) = .empty,
    keep_queue: std.ArrayList(u64) = .empty,
    release_handles: std.ArrayList(u64) = .empty,
    work_queue: std.ArrayList(WorkItem) = .empty,
    turn_arena: std.heap.ArenaAllocator,
    // Output buffers alive until release().
    out_records: std.ArrayList(u8) = .empty,
    out_views: std.ArrayList(View) = .empty,
    out_bodies: std.ArrayList([]u8) = .empty,

    pub fn afterFailure(self: *const Runtime) bool {
        return self.after_failure;
    }

    pub fn reopen(self: *Runtime) void {
        self.reopen_flag = true;
    }

    pub fn app(self: *Runtime, comptime AppT: type) *AppT {
        return @ptrCast(@alignCast(self.app_ptr.?));
    }

    fn findCall(self: *Runtime, call_id: u64) ?*Call {
        for (self.calls.items) |c| {
            if (c.id == call_id) return c;
        }
        return null;
    }

    fn unlinkCall(self: *Runtime, call_id: u64, run_drops: bool) void {
        for (self.calls.items, 0..) |c, i| {
            if (c.id == call_id) {
                _ = self.calls.orderedRemove(i);
                if (run_drops) {
                    var j = c.drops.items.len;
                    while (j > 0) {
                        j -= 1;
                        const h = c.drops.items[j];
                        h.fn_ptr(h.ctx);
                    }
                }
                c.drops.deinit(allocator);
                allocator.destroy(c);
                return;
            }
        }
    }

    fn dropCall(self: *Runtime, call_id: u64) void {
        // Remove queued unsent work for this call.
        var wi: usize = 0;
        while (wi < self.work_queue.items.len) {
            if (self.work_queue.items[wi].call_id == call_id) {
                var w = self.work_queue.orderedRemove(wi);
                w.record.deinit(allocator);
                if (w.body) |b| allocator.free(b);
            } else {
                wi += 1;
            }
        }
        var ri: usize = 0;
        while (ri < self.reqs.items.len) {
            if (self.reqs.items[ri].call_id == call_id) {
                const p = self.reqs.orderedRemove(ri);
                if (p.on_drop) |f| f(p.ctx);
            } else {
                ri += 1;
            }
        }
        var ki: usize = 0;
        while (ki < self.keeps.items.len) {
            if (self.keeps.items[ki].call_id == call_id) {
                const k = self.keeps.orderedRemove(ki);
                if (k.on_drop) |f| f(k.ctx);
            } else {
                ki += 1;
            }
        }
        self.unlinkCall(call_id, true);
    }

    fn pushWork(self: *Runtime, item: WorkItem) void {
        self.work_queue.append(allocator, item) catch @trap();
    }

    fn queueHttp(
        self: *Runtime,
        call_id: u64,
        req: *HttpRequest,
        on_call_reply: ?HttpCb,
        on_spawn_reply: ?SpawnHttpCb,
        on_drop: ?DropCb,
        ctx: ?*anyopaque,
    ) void {
        const req_id = self.next_req;
        self.next_req += 1;
        self.reqs.append(allocator, .{
            .call_id = call_id,
            .req_id = req_id,
            .on_call_reply = on_call_reply,
            .on_spawn_reply = on_spawn_reply,
            .on_drop = on_drop,
            .ctx = ctx,
        }) catch @trap();

        var rec: std.ArrayList(u8) = .empty;
        var w = slab.ValWriter{ .buf = &rec, .alloc = allocator };
        w.listHeader(8) catch @trap();
        w.f64Val(WORK_SEND) catch @trap();
        w.f64Val(@floatFromInt(call_id)) catch @trap();
        w.f64Val(@floatFromInt(req_id)) catch @trap();
        w.textVal(req.method) catch @trap();
        w.textVal(req.url) catch @trap();
        w.listHeader(@intCast(req.headers.items.len)) catch @trap();
        for (req.headers.items) |h| {
            w.listHeader(2) catch @trap();
            w.textVal(h.name) catch @trap();
            w.textVal(h.value) catch @trap();
        }
        var body_copy: ?[]u8 = null;
        if (req.body_bytes) |b| {
            const copy = allocator.alloc(u8, b.len) catch @trap();
            if (b.len > 0) @memcpy(copy, b);
            body_copy = copy;
        }
        self.pushWork(.{
            .call_id = call_id,
            .record = rec,
            .body = body_copy,
            .is_send = true,
            .has_timeout = req.has_timeout,
            .timeout_ms = req.timeout_ms,
        });
    }

    fn queueKeep(self: *Runtime, call_id: u64, view: View, on_kept: KeptCb, on_drop: ?DropCb, ctx: ?*anyopaque) void {
        var already = false;
        for (self.keep_queue.items) |h| {
            if (h == view.handle) {
                already = true;
                break;
            }
        }
        if (!already) self.keep_queue.append(allocator, view.handle) catch @trap();
        self.keeps.append(allocator, .{
            .call_id = call_id,
            .view = view,
            .on_kept = on_kept,
            .on_drop = on_drop,
            .ctx = ctx,
        }) catch @trap();
    }

    pub fn openImpl(host: ?*const Host, hooks: Hooks) ?*anyopaque {
        const h = host orelse return null;
        const rt = allocator.create(Runtime) catch return null;
        rt.* = .{
            .host = h.*,
            .hooks = hooks,
            .turn_arena = std.heap.ArenaAllocator.init(allocator),
        };
        return rt;
    }

    pub fn releaseImpl(raw: ?*anyopaque) void {
        const rt: *Runtime = @ptrCast(@alignCast(raw orelse return));
        rt.out_records.deinit(allocator);
        rt.out_records = .empty;
        rt.out_views.deinit(allocator);
        rt.out_views = .empty;
        for (rt.out_bodies.items) |b| allocator.free(b);
        rt.out_bodies.deinit(allocator);
        rt.out_bodies = .empty;
    }

    pub fn closeImpl(raw: ?*anyopaque) void {
        const rt: *Runtime = @ptrCast(@alignCast(raw orelse return));
        for (rt.reqs.items) |p| {
            if (p.on_drop) |f| f(p.ctx);
        }
        rt.reqs.deinit(allocator);
        for (rt.keeps.items) |k| {
            if (k.on_drop) |f| f(k.ctx);
        }
        rt.keeps.deinit(allocator);
        while (rt.calls.items.len > 0) {
            rt.unlinkCall(rt.calls.items[0].id, true);
        }
        rt.calls.deinit(allocator);
        for (rt.work_queue.items) |*w| {
            w.record.deinit(allocator);
            if (w.body) |b| allocator.free(b);
        }
        rt.work_queue.deinit(allocator);
        rt.keep_queue.deinit(allocator);
        rt.release_handles.deinit(allocator);
        if (rt.hooks.app_close) |close_fn| close_fn(rt.app_ptr, allocator);
        rt.turn_arena.deinit();
        releaseImpl(raw);
        allocator.destroy(rt);
    }

    pub fn turnImpl(raw: ?*anyopaque, events_ptr: ?*const Batch, work_ptr: ?*Batch) i32 {
        const rt: *Runtime = @ptrCast(@alignCast(raw orelse return 2));
        const events = events_ptr orelse return 2;
        const work = work_ptr orelse return 2;
        work.* = .{
            .records = .{ .data = null, .length = 0 },
            .views = null,
            .view_count = 0,
        };
        rt.turning = true;
        defer {
            rt.turning = false;
            rt.turn_seq += 1;
            _ = rt.turn_arena.reset(.retain_capacity);
        }

        const ev_views: []const View = if (events.view_count > 0) events.views.?[0..events.view_count] else &.{};
        const arena = rt.turn_arena.allocator();

        if (events.records.length > 0) {
            var r = slab.ValReader{ .data = events.records.slice() };
            const count = r.readListLen() catch return 2;
            for (0..count) |_| {
                const fields = r.readListLen() catch return 2;
                if (fields < 1) return 2;
                const kind: i32 = @intFromFloat(r.readF64() catch return 2);
                switch (kind) {
                    EV_OPENED => {
                        if (fields != 2) return 2;
                        rt.after_failure = r.readBool() catch return 2;
                        if (rt.hooks.app_open) |open_fn| {
                            rt.app_ptr = open_fn(rt);
                        }
                    },
                    EV_CALL => {
                        if (fields != 5) return 2;
                        const call_id: u64 = @intFromFloat(r.readF64() catch return 2);
                        const source = r.readText() catch return 2;
                        const args_start = r.pos;
                        r.skip() catch return 2;
                        const args_end = r.pos;
                        const place_count = r.readListLen() catch return 2;
                        const tables = arena.alloc(View, place_count) catch return 2;
                        for (0..place_count) |t| {
                            const place: usize = @intFromFloat(r.readF64() catch return 2);
                            if (place >= ev_views.len) return 2;
                            tables[t] = ev_views[place];
                        }
                        const call = allocator.create(Call) catch return 2;
                        call.* = .{ .id = call_id, .rt = rt };
                        rt.calls.append(allocator, call) catch return 2;
                        var args_r = slab.ValReader{ .data = r.data[args_start..args_end] };
                        const ok = if (rt.hooks.dispatch) |d|
                            d(rt, call, source, &args_r, tables)
                        else
                            false;
                        if (!ok) call.fail("E_UNKNOWN", source);
                    },
                    EV_DROPPED => {
                        if (fields != 2) return 2;
                        const call_id: u64 = @intFromFloat(r.readF64() catch return 2);
                        rt.dropCall(call_id);
                    },
                    EV_REPLY => {
                        if (fields != 5) return 2;
                        const req_id: u64 = @intFromFloat(r.readF64() catch return 2);
                        const status: u16 = @intFromFloat(r.readF64() catch return 2);
                        const hcount = r.readListLen() catch return 2;
                        const hdrs = arena.alloc(Header, hcount) catch return 2;
                        for (0..hcount) |hi| {
                            const pair = r.readListLen() catch return 2;
                            if (pair != 2) return 2;
                            hdrs[hi] = .{
                                .name = r.readText() catch return 2,
                                .value = r.readText() catch return 2,
                            };
                        }
                        const place: usize = @intFromFloat(r.readF64() catch return 2);
                        if (place >= ev_views.len) return 2;
                        const body = readViewBytes(arena, ev_views[place]) catch return 2;
                        rt.deliverReply(req_id, .{
                            .ok = true,
                            .status = status,
                            .headers = hdrs,
                            .body = body,
                            .err_msg = "",
                        });
                    },
                    EV_REPLY_FAILED => {
                        if (fields != 3) return 2;
                        const req_id: u64 = @intFromFloat(r.readF64() catch return 2);
                        const reason = r.readText() catch return 2;
                        rt.deliverReply(req_id, .{
                            .ok = false,
                            .status = 0,
                            .headers = &.{},
                            .body = &.{},
                            .err_msg = reason,
                        });
                    },
                    EV_KEPT => {
                        if (fields != 3) return 2;
                        const handle: u64 = @intFromFloat(r.readF64() catch return 2);
                        const kept_ok = r.readBool() catch return 2;
                        rt.deliverKept(handle, kept_ok);
                    },
                    else => {
                        for (1..fields) |_| r.skip() catch return 2;
                    },
                }
            }
        }

        // Flush work items into output batch, splitting across turns with WORK_AGAIN if needed.
        releaseImpl(raw);
        var w = slab.ValWriter{ .buf = &rt.out_records, .alloc = allocator };
        w.listHeader(0) catch return 2;
        var emitted: u32 = 0;
        var batch_bytes: usize = 5;
        var more = false;

        // 1. Emit pending KEEP requests from this turn.
        while (rt.keep_queue.items.len > 0) {
            if (emitted + 2 >= LIMIT_RECORDS) {
                more = true;
                break;
            }
            const handle = rt.keep_queue.orderedRemove(0);
            const before = rt.out_records.items.len;
            w.listHeader(2) catch return 2;
            w.f64Val(WORK_KEEP) catch return 2;
            w.f64Val(@floatFromInt(handle)) catch return 2;
            batch_bytes += rt.out_records.items.len - before;
            emitted += 1;
        }

        // 2. Emit pending RELEASE requests.
        while (!more and rt.release_handles.items.len > 0) {
            if (emitted + 2 >= LIMIT_RECORDS) {
                more = true;
                break;
            }
            const handle = rt.release_handles.orderedRemove(0);
            const before = rt.out_records.items.len;
            w.listHeader(2) catch return 2;
            w.f64Val(WORK_RELEASE) catch return 2;
            w.f64Val(@floatFromInt(handle)) catch return 2;
            batch_bytes += rt.out_records.items.len - before;
            emitted += 1;
        }

        // 3. Emit work_queue items (ANSWER, FAIL, SEND).
        while (!more and rt.work_queue.items.len > 0) {
            const item = &rt.work_queue.items[0];
            const extra_bytes = item.record.items.len + (if (item.body) |b| b.len else 0) + 32;
            if (emitted > 0 and (emitted + 2 >= LIMIT_RECORDS or batch_bytes + extra_bytes > LIMIT_BYTES)) {
                more = true;
                break;
            }
            var taken = rt.work_queue.orderedRemove(0);
            defer taken.record.deinit(allocator);
            const before = rt.out_records.items.len;
            rt.out_records.appendSlice(allocator, taken.record.items) catch return 2;
            if (taken.is_send) {
                if (taken.body) |b| {
                    const place = rt.out_views.items.len;
                    rt.out_views.append(allocator, .{
                        .handle = 0,
                        .bytes = .{ .data = if (b.len > 0) b.ptr else null, .length = b.len },
                    }) catch return 2;
                    rt.out_bodies.append(allocator, b) catch return 2;
                    w.someVal() catch return 2;
                    w.f64Val(@floatFromInt(place)) catch return 2;
                    batch_bytes += b.len;
                } else {
                    w.noneVal() catch return 2;
                }
                if (taken.has_timeout) {
                    w.someVal() catch return 2;
                    w.f64Val(@floatFromInt(taken.timeout_ms)) catch return 2;
                } else {
                    w.noneVal() catch return 2;
                }
            }
            batch_bytes += rt.out_records.items.len - before;
            emitted += 1;
        }

        if (rt.reopen_flag) {
            rt.reopen_flag = false;
            w.listHeader(1) catch return 2;
            w.f64Val(WORK_REOPEN) catch return 2;
            emitted += 1;
        } else if (more) {
            w.listHeader(1) catch return 2;
            w.f64Val(WORK_AGAIN) catch return 2;
            emitted += 1;
        }

        if (emitted > 0) {
            std.mem.writeInt(u32, rt.out_records.items[1..5], emitted, .little);
            work.records = .{ .data = rt.out_records.items.ptr, .length = rt.out_records.items.len };
            if (rt.out_views.items.len > 0) {
                work.views = rt.out_views.items.ptr;
                work.view_count = rt.out_views.items.len;
            }
        } else {
            rt.out_records.deinit(allocator);
            rt.out_records = .empty;
        }
        return 0;
    }

    fn deliverReply(self: *Runtime, req_id: u64, reply: HttpReply) void {
        var found: ?PendingReq = null;
        for (self.reqs.items, 0..) |p, i| {
            if (p.req_id == req_id) {
                found = self.reqs.orderedRemove(i);
                break;
            }
        }
        const hit = found orelse return;
        if (hit.call_id == SESSION) {
            if (hit.on_spawn_reply) |cb| cb(self, reply, hit.ctx);
            return;
        }
        if (self.findCall(hit.call_id)) |call| {
            if (hit.on_call_reply) |cb| cb(call, reply, hit.ctx);
        } else if (hit.on_drop) |f| {
            f(hit.ctx);
        }
    }

    fn deliverKept(self: *Runtime, handle: u64, ok: bool) void {
        var i: usize = 0;
        while (i < self.keeps.items.len) {
            if (self.keeps.items[i].view.handle == handle) {
                const k = self.keeps.orderedRemove(i);
                if (self.findCall(k.call_id)) |call| {
                    if (ok) {
                        const bytes = readViewBytes(allocator, k.view) catch {
                            k.on_kept(call, null, k.ctx);
                            continue;
                        };
                        const kh = allocator.create(KeptHandle) catch @trap();
                        kh.* = .{
                            .rt = self,
                            .handle = handle,
                            .bytes = bytes,
                            .wasm_owned = is_wasm,
                            .refs = 1,
                        };
                        k.on_kept(call, kh, k.ctx);
                    } else {
                        k.on_kept(call, null, k.ctx);
                    }
                } else if (k.on_drop) |f| {
                    f(k.ctx);
                }
            } else {
                i += 1;
            }
        }
    }
};

// --- Export encoding helper used by generated `exact_entry.zig` ---
pub const DirectExport = struct {
    name: []const u8,
    digest: []const u8,
    ptr: ?*const anyopaque,
};

pub fn encodeExports(sources: []const []const u8, direct: []const DirectExport) Bytes {
    var buf: std.ArrayList(u8) = .empty;
    var w = slab.ValWriter{ .buf = &buf, .alloc = allocator };
    w.listHeader(@intCast(sources.len + direct.len)) catch @trap();
    for (sources) |s| {
        w.listHeader(3) catch @trap();
        w.f64Val(EXPORT_SOURCE) catch @trap();
        w.textVal(s) catch @trap();
        w.textVal("") catch @trap();
    }
    for (direct) |d| {
        w.listHeader(3) catch @trap();
        w.f64Val(EXPORT_FUNCTION) catch @trap();
        w.textVal(d.name) catch @trap();
        w.textVal(d.digest) catch @trap();
    }
    return .{ .data = buf.items.ptr, .length = buf.items.len };
}

pub fn makeWasmHost(host: *const Host) Host {
    return .{
        .opening = host.opening,
        .context = host.context,
        .wake = wasmWakeTrampoline,
    };
}
