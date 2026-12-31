//! Zig 0.15.2 host services (timers, clock, random, app life, secrets, files, background,
//! packages, platform main-thread handles, streams, refresh) over `exact_zig_bridge.c`
//! (LLP 1279 step 6d). Zero duplicate wire record encoders.

const std = @import("std");
const exact = @import("exact_app.zig");
const abi = exact.abi;
const slab = exact.slab;

pub const CSvcReply = extern struct {
    ok: bool,
    has_data: bool,
    data: exact.Bytes,
    meta: exact.Bytes,
    code: exact.CStr,
    message: exact.CStr,
    task_id: u64,
    has_remaining_ms: bool,
    remaining_ms: f64,
};

pub const CPkgReply = extern struct {
    ok: bool,
    value: exact.Bytes,
    views: ?[*]const exact.Bytes,
    view_count: usize,
    code: exact.CStr,
    message: exact.CStr,
};

pub const CFileDirsInfo = extern struct {
    data: exact.CStr,
    caches: exact.CStr,
    temp: exact.CStr,
    has_shared: bool,
    shared: exact.CStr,
    has_assets: bool,
    assets: exact.CStr,
};

pub const CBgAvailabilityInfo = extern struct {
    lifetime: exact.CStr,
    reason: exact.CStr,
};

pub const PlatformKind = enum(u32) {
    hostless = abi.PLATFORM_HOSTLESS,
    ios = abi.PLATFORM_IOS,
    macos = abi.PLATFORM_MACOS,
    android = abi.PLATFORM_ANDROID,
    windows = abi.PLATFORM_WINDOWS,
    linux = abi.PLATFORM_LINUX,
    web = abi.PLATFORM_WEB,
    watchos = abi.PLATFORM_WATCHOS,

    pub fn label(self: PlatformKind) []const u8 {
        return switch (self) {
            .hostless => "hostless",
            .ios => "ios",
            .macos => "macos",
            .android => "android",
            .windows => "windows",
            .linux => "linux",
            .web => "web",
            .watchos => "watchos",
        };
    }
};

pub const PlatformHandles = extern struct {
    size: u32,
    platform_kind: u32,
    android_application: ?*anyopaque,
    android_activity: ?*anyopaque,
    java_vm: ?*anyopaque,
    class_loader: ?*anyopaque,
    ios_window_scene: ?*anyopaque,
    ios_window: ?*anyopaque,
    ios_view_controller: ?*anyopaque,
    macos_window: ?*anyopaque,
    windows_hwnd: ?*anyopaque,
    linux_gtk_window: ?*anyopaque,

    pub fn kind(self: *const PlatformHandles) PlatformKind {
        return std.meta.intToEnum(PlatformKind, self.platform_kind) catch .hostless;
    }
};

pub const CTimerCb = *const fn (?*exact.Call, u64, ?*anyopaque) callconv(.c) void;
pub const CLifeCb = *const fn (*exact.Runtime, i32, u64, ?*anyopaque) callconv(.c) void;
pub const CSvcCb = *const fn (?*exact.Call, *const CSvcReply, ?*anyopaque) callconv(.c) void;
pub const CPkgCb = *const fn (?*exact.Call, *const CPkgReply, ?*anyopaque) callconv(.c) void;
pub const CPkgEventCb = *const fn (?*exact.Call, i32, *const CPkgReply, ?*anyopaque) callconv(.c) void;
pub const CMainFn = *const fn (?*anyopaque, ?*const PlatformHandles) callconv(.c) void;
pub const CStreamDemandCb = *const fn (?*exact.Call, u32, ?*anyopaque) callconv(.c) void;

extern fn exact_zig_timer_set(*exact.Runtime, u64, u64, ?CTimerCb, ?exact.CDropCb, ?*anyopaque) callconv(.c) u64;
extern fn exact_zig_timer_clear(*exact.Runtime, u64) callconv(.c) void;
extern fn exact_zig_now_ms(*exact.Runtime) callconv(.c) u64;
extern fn exact_zig_mono_ns(*exact.Runtime) callconv(.c) u64;
extern fn exact_zig_random_bytes(*exact.Runtime, ?[*]u8, usize) callconv(.c) void;

extern fn exact_zig_life_state(*exact.Runtime) callconv(.c) i32;
extern fn exact_zig_life_on_event(*exact.Runtime, ?CLifeCb, ?*anyopaque) callconv(.c) void;
extern fn exact_zig_life_begin_task(*exact.Call, ?[*]const u8, usize, CSvcCb, ?exact.CDropCb, ?*anyopaque) callconv(.c) void;
extern fn exact_zig_life_end_task(*exact.Runtime, u64) callconv(.c) void;

extern fn exact_zig_secret_send(
    *exact.Call,
    i32,
    ?[*]const u8,
    usize,
    ?[*]const u8,
    usize,
    bool,
    bool,
    i32,
    i32,
    ?[*]const u8,
    usize,
    ?[*]const u8,
    usize,
    CSvcCb,
    ?exact.CDropCb,
    ?*anyopaque,
) callconv(.c) void;

extern fn exact_zig_file_send(
    *exact.Call,
    i32,
    ?[*]const u8,
    usize,
    ?[*]const u8,
    usize,
    bool,
    CSvcCb,
    ?exact.CDropCb,
    ?*anyopaque,
) callconv(.c) void;
extern fn exact_zig_file_decode_dirs(?[*]const u8, usize, *CFileDirsInfo) callconv(.c) bool;

extern fn exact_zig_bg_send(*exact.Call, i32, ?[*]const u8, usize, CSvcCb, ?exact.CDropCb, ?*anyopaque) callconv(.c) void;
extern fn exact_zig_bg_register(
    *exact.Call,
    ?[*]const u8,
    usize,
    ?[*]const u8,
    usize,
    ?[*]const u8,
    usize,
    bool,
    f64,
    bool,
    bool,
    CSvcCb,
    ?exact.CDropCb,
    ?*anyopaque,
) callconv(.c) void;
extern fn exact_zig_bg_request(
    *exact.Call,
    ?[*]const u8,
    usize,
    bool,
    f64,
    bool,
    bool,
    CSvcCb,
    ?exact.CDropCb,
    ?*anyopaque,
) callconv(.c) void;
extern fn exact_zig_bg_decode_availability(?[*]const u8, usize, *CBgAvailabilityInfo) callconv(.c) bool;

extern fn exact_zig_package_call(
    *exact.Call,
    ?[*]const u8,
    usize,
    ?[*]const u8,
    usize,
    ?[*]const u8,
    usize,
    ?[*]const exact.Bytes,
    usize,
    CPkgCb,
    ?exact.CDropCb,
    ?*anyopaque,
) callconv(.c) void;
extern fn exact_zig_package_subscribe(
    *exact.Call,
    ?[*]const u8,
    usize,
    ?[*]const u8,
    usize,
    ?[*]const u8,
    usize,
    ?[*]const exact.Bytes,
    usize,
    CPkgEventCb,
    ?exact.CDropCb,
    ?*anyopaque,
) callconv(.c) u64;
extern fn exact_zig_package_unsubscribe(*exact.Runtime, u64) callconv(.c) void;
extern fn exact_zig_pkg_resolve_bytes(
    *exact.Runtime,
    ?[*]const u8,
    usize,
    ?[*]const exact.Bytes,
    usize,
    *exact.Bytes,
) callconv(.c) bool;

extern fn exact_zig_platform_main_thread(
    *exact.Call,
    CMainFn,
    exact.CDropCb,
    ?*anyopaque,
    CSvcCb,
    ?exact.CDropCb,
    ?*anyopaque,
) callconv(.c) void;

extern fn exact_zig_stream_open(*exact.Call, i32, u32) callconv(.c) void;
extern fn exact_zig_stream_on_demand(*exact.Call, ?CStreamDemandCb, ?exact.CDropCb, ?*anyopaque) callconv(.c) void;
extern fn exact_zig_stream_emit(*exact.Call, ?[*]const u8, usize) callconv(.c) void;
extern fn exact_zig_stream_emit_table(*exact.Call, exact.TableRef) callconv(.c) void;
extern fn exact_zig_stream_emit_bytes(*exact.Call, ?[*]const u8, usize) callconv(.c) void;
extern fn exact_zig_stream_end(*exact.Call) callconv(.c) void;

extern fn exact_zig_refresh(*exact.Runtime, ?[*]const u8, usize) callconv(.c) void;
extern fn exact_zig_refresh_all(*exact.Runtime) callconv(.c) void;

extern fn exact_zig_svc_meta_bool(?[*]const u8, usize) callconv(.c) bool;
extern fn exact_zig_svc_meta_is_none(?[*]const u8, usize) callconv(.c) bool;
extern fn exact_zig_svc_meta_first_str(?[*]const u8, usize) callconv(.c) exact.CStr;

// --- Idiomatic Zig reply structs and callbacks ---
pub const SvcReply = struct {
    ok: bool,
    has_data: bool,
    data: []const u8,
    meta: []const u8,
    code: []const u8,
    message: []const u8,
    task_id: u64,
    remaining_ms: ?f64,

    pub fn metaBool(self: SvcReply) bool {
        return exact_zig_svc_meta_bool(if (self.meta.len > 0) self.meta.ptr else null, self.meta.len);
    }

    pub fn metaIsNone(self: SvcReply) bool {
        return exact_zig_svc_meta_is_none(if (self.meta.len > 0) self.meta.ptr else null, self.meta.len);
    }

    pub fn metaFirstStr(self: SvcReply) []const u8 {
        return exact_zig_svc_meta_first_str(if (self.meta.len > 0) self.meta.ptr else null, self.meta.len).slice();
    }
};

pub const PkgReply = struct {
    ok: bool,
    value: []const u8,
    views: []const []const u8,
    code: []const u8,
    message: []const u8,
};

pub const SvcCb = *const fn (*exact.Call, SvcReply, ?*anyopaque) void;
pub const TimerCb = *const fn (?*exact.Call, u64, ?*anyopaque) void;
pub const LifeCb = *const fn (*exact.Runtime, i32, u64, ?*anyopaque) void;
pub const PkgCb = *const fn (*exact.Call, PkgReply, ?*anyopaque) void;
pub const PkgEventCb = *const fn (*exact.Call, i32, PkgReply, ?*anyopaque) void;

const SvcThunk = struct {
    cb: SvcCb,
    on_drop: ?exact.DropCb,
    ctx: ?*anyopaque,

    fn cReply(call: ?*exact.Call, r: *const CSvcReply, ud: ?*anyopaque) callconv(.c) void {
        const self: *SvcThunk = @ptrCast(@alignCast(ud orelse return));
        const cb = self.cb;
        const ctx = self.ctx;
        exact.allocator.destroy(self);
        if (call) |c| {
            cb(c, .{
                .ok = r.ok,
                .has_data = r.has_data,
                .data = r.data.slice(),
                .meta = r.meta.slice(),
                .code = r.code.slice(),
                .message = r.message.slice(),
                .task_id = r.task_id,
                .remaining_ms = if (r.has_remaining_ms) r.remaining_ms else null,
            }, ctx);
        }
    }

    fn cDrop(ud: ?*anyopaque) callconv(.c) void {
        const self: *SvcThunk = @ptrCast(@alignCast(ud orelse return));
        const on_drop = self.on_drop;
        const ctx = self.ctx;
        exact.allocator.destroy(self);
        if (on_drop) |f| f(ctx);
    }
};

fn makeSvcThunk(cb: SvcCb, on_drop: ?exact.DropCb, ctx: ?*anyopaque) *SvcThunk {
    const t = exact.allocator.create(SvcThunk) catch @trap();
    t.* = .{ .cb = cb, .on_drop = on_drop, .ctx = ctx };
    return t;
}

const TimerThunk = struct {
    cb: ?TimerCb,
    on_drop: ?exact.DropCb,
    ctx: ?*anyopaque,

    fn cFire(call: ?*exact.Call, tid: u64, ud: ?*anyopaque) callconv(.c) void {
        const self: *TimerThunk = @ptrCast(@alignCast(ud orelse return));
        const cb = self.cb;
        const ctx = self.ctx;
        exact.allocator.destroy(self);
        if (cb) |f| f(call, tid, ctx);
    }

    fn cDrop(ud: ?*anyopaque) callconv(.c) void {
        const self: *TimerThunk = @ptrCast(@alignCast(ud orelse return));
        const on_drop = self.on_drop;
        const ctx = self.ctx;
        exact.allocator.destroy(self);
        if (on_drop) |f| f(ctx);
    }
};

// --- Clock, random, and timers ---
pub fn nowMs(rt: *exact.Runtime) u64 {
    return exact_zig_now_ms(rt);
}

pub fn monoNs(rt: *exact.Runtime) u64 {
    return exact_zig_mono_ns(rt);
}

pub fn randomBytes(rt: *exact.Runtime, out: []u8) void {
    exact_zig_random_bytes(rt, if (out.len > 0) out.ptr else null, out.len);
}

pub const timers = struct {
    pub fn set(call: *exact.Call, delay_ms: u64, ctx: ?*anyopaque, on_fire: ?TimerCb, on_drop: ?exact.DropCb) u64 {
        return setRt(call.runtime(), call.id(), delay_ms, ctx, on_fire, on_drop);
    }

    pub fn setSession(rt: *exact.Runtime, delay_ms: u64, ctx: ?*anyopaque, on_fire: ?TimerCb, on_drop: ?exact.DropCb) u64 {
        return setRt(rt, exact.SESSION, delay_ms, ctx, on_fire, on_drop);
    }

    fn setRt(rt: *exact.Runtime, call_id: u64, delay_ms: u64, ctx: ?*anyopaque, on_fire: ?TimerCb, on_drop: ?exact.DropCb) u64 {
        const t = exact.allocator.create(TimerThunk) catch @trap();
        t.* = .{ .cb = on_fire, .on_drop = on_drop, .ctx = ctx };
        return exact_zig_timer_set(rt, call_id, delay_ms, TimerThunk.cFire, TimerThunk.cDrop, t);
    }

    pub fn clear(rt: *exact.Runtime, timer_id: u64) void {
        exact_zig_timer_clear(rt, timer_id);
    }
};

// --- App life ---
pub const life = struct {
    pub const State = enum(i32) {
        foreground = abi.LIFE_FOREGROUND,
        background = abi.LIFE_BACKGROUND,
    };

    pub fn state(rt: *exact.Runtime) State {
        return if (exact_zig_life_state(rt) == abi.LIFE_BACKGROUND) .background else .foreground;
    }

    pub fn beginBackgroundTask(
        call: *exact.Call,
        name: []const u8,
        ctx: ?*anyopaque,
        on_reply: SvcCb,
        on_drop: ?exact.DropCb,
    ) void {
        const t = makeSvcThunk(on_reply, on_drop, ctx);
        exact_zig_life_begin_task(
            call,
            if (name.len > 0) name.ptr else null,
            name.len,
            SvcThunk.cReply,
            SvcThunk.cDrop,
            t,
        );
    }

    pub fn endBackgroundTask(rt: *exact.Runtime, task_id: u64) void {
        exact_zig_life_end_task(rt, task_id);
    }
};

// --- Secrets & hardware keys ---
pub const secrets = struct {
    pub const Options = struct {
        accessible: i32 = abi.SECRET_ACCESSIBLE_AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY,
        unlock: i32 = abi.SECRET_UNLOCK_NONE,
        prompt: []const u8 = "",
        access_group: []const u8 = "",
    };

    pub fn send(
        call: *exact.Call,
        action: i32,
        key: []const u8,
        data: ?[]const u8,
        opts: ?Options,
        ctx: ?*anyopaque,
        on_reply: SvcCb,
        on_drop: ?exact.DropCb,
    ) void {
        const t = makeSvcThunk(on_reply, on_drop, ctx);
        const o = opts orelse Options{};
        exact_zig_secret_send(
            call,
            action,
            if (key.len > 0) key.ptr else null,
            key.len,
            if (data) |d| (if (d.len > 0) d.ptr else null) else null,
            if (data) |d| d.len else 0,
            data != null,
            opts != null,
            o.accessible,
            o.unlock,
            if (o.prompt.len > 0) o.prompt.ptr else null,
            o.prompt.len,
            if (o.access_group.len > 0) o.access_group.ptr else null,
            o.access_group.len,
            SvcThunk.cReply,
            SvcThunk.cDrop,
            t,
        );
    }

    pub fn read(call: *exact.Call, key: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.SECRET_READ, key, null, null, ctx, cb, on_drop);
    }
    pub fn write(call: *exact.Call, key: []const u8, data: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.SECRET_WRITE, key, data, null, ctx, cb, on_drop);
    }
    pub fn delete(call: *exact.Call, key: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.SECRET_DELETE, key, null, null, ctx, cb, on_drop);
    }
    pub fn keyMake(call: *exact.Call, name: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.SECRET_KEY_MAKE, name, null, null, ctx, cb, on_drop);
    }
    pub fn keyPublic(call: *exact.Call, name: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.SECRET_KEY_PUBLIC, name, null, null, ctx, cb, on_drop);
    }
    pub fn keySign(call: *exact.Call, name: []const u8, msg: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.SECRET_KEY_SIGN, name, msg, null, ctx, cb, on_drop);
    }
    pub fn keyAgree(call: *exact.Call, name: []const u8, peer_pub: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.SECRET_KEY_AGREE, name, peer_pub, null, ctx, cb, on_drop);
    }
    pub fn keyDelete(call: *exact.Call, name: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.SECRET_KEY_DELETE, name, null, null, ctx, cb, on_drop);
    }
};

// --- Files ---
pub const files = struct {
    pub const Dirs = struct {
        data: []const u8,
        caches: []const u8,
        temp: []const u8,
        shared: ?[]const u8,
        assets: ?[]const u8,
    };

    pub fn send(
        call: *exact.Call,
        action: i32,
        arg: []const u8,
        data: ?[]const u8,
        ctx: ?*anyopaque,
        cb: SvcCb,
        on_drop: ?exact.DropCb,
    ) void {
        const t = makeSvcThunk(cb, on_drop, ctx);
        exact_zig_file_send(
            call,
            action,
            if (arg.len > 0) arg.ptr else null,
            arg.len,
            if (data) |d| (if (d.len > 0) d.ptr else null) else null,
            if (data) |d| d.len else 0,
            data != null,
            SvcThunk.cReply,
            SvcThunk.cDrop,
            t,
        );
    }

    pub fn dirs(call: *exact.Call, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.FILE_DIRS, "", null, ctx, cb, on_drop);
    }
    pub fn decodeDirs(meta: []const u8) ?Dirs {
        var info: CFileDirsInfo = undefined;
        if (!exact_zig_file_decode_dirs(if (meta.len > 0) meta.ptr else null, meta.len, &info)) return null;
        return .{
            .data = info.data.slice(),
            .caches = info.caches.slice(),
            .temp = info.temp.slice(),
            .shared = if (info.has_shared) info.shared.slice() else null,
            .assets = if (info.has_assets) info.assets.slice() else null,
        };
    }
    pub fn asset(call: *exact.Call, path: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.FILE_ASSET, path, null, ctx, cb, on_drop);
    }
    pub fn privateRead(call: *exact.Call, path: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.FILE_PRIVATE_READ, path, null, ctx, cb, on_drop);
    }
    pub fn privateWrite(call: *exact.Call, path: []const u8, data: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.FILE_PRIVATE_WRITE, path, data, ctx, cb, on_drop);
    }
    pub fn privateRemove(call: *exact.Call, path: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.FILE_PRIVATE_REMOVE, path, null, ctx, cb, on_drop);
    }
    pub fn privateList(call: *exact.Call, dir: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        send(call, abi.FILE_PRIVATE_LIST, dir, null, ctx, cb, on_drop);
    }
};

// --- Background work ---
pub const background = struct {
    pub const Availability = struct {
        lifetime: []const u8,
        reason: []const u8,
    };

    pub const TaskSpec = struct {
        kind: []const u8 = "refresh",
        handler: []const u8,
        earliest_ms: ?f64 = null,
        requires_network: bool = false,
        requires_charging: bool = false,
    };

    pub fn availability(call: *exact.Call, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        const t = makeSvcThunk(cb, on_drop, ctx);
        exact_zig_bg_send(call, abi.BG_AVAILABILITY, null, 0, SvcThunk.cReply, SvcThunk.cDrop, t);
    }

    pub fn decodeAvailability(meta: []const u8) ?Availability {
        var info: CBgAvailabilityInfo = undefined;
        if (!exact_zig_bg_decode_availability(if (meta.len > 0) meta.ptr else null, meta.len, &info)) return null;
        return .{ .lifetime = info.lifetime.slice(), .reason = info.reason.slice() };
    }

    pub fn register(call: *exact.Call, id: []const u8, spec: TaskSpec, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        const t = makeSvcThunk(cb, on_drop, ctx);
        exact_zig_bg_register(
            call,
            if (id.len > 0) id.ptr else null,
            id.len,
            if (spec.kind.len > 0) spec.kind.ptr else null,
            spec.kind.len,
            if (spec.handler.len > 0) spec.handler.ptr else null,
            spec.handler.len,
            spec.earliest_ms != null,
            spec.earliest_ms orelse 0.0,
            spec.requires_network,
            spec.requires_charging,
            SvcThunk.cReply,
            SvcThunk.cDrop,
            t,
        );
    }

    pub fn unregister(call: *exact.Call, id: []const u8, ctx: ?*anyopaque, cb: SvcCb, on_drop: ?exact.DropCb) void {
        const t = makeSvcThunk(cb, on_drop, ctx);
        exact_zig_bg_send(
            call,
            abi.BG_UNREGISTER,
            if (id.len > 0) id.ptr else null,
            id.len,
            SvcThunk.cReply,
            SvcThunk.cDrop,
            t,
        );
    }
};

// --- Device packages ---
const PkgThunk = struct {
    cb: PkgCb,
    on_drop: ?exact.DropCb,
    ctx: ?*anyopaque,

    fn cReply(call: ?*exact.Call, r: *const CPkgReply, ud: ?*anyopaque) callconv(.c) void {
        const self: *PkgThunk = @ptrCast(@alignCast(ud orelse return));
        const cb = self.cb;
        const ctx = self.ctx;
        exact.allocator.destroy(self);
        if (call) |c| {
            const arena = c.turnAllocator();
            const views = copyViews(arena, r.views, r.view_count);
            cb(c, .{
                .ok = r.ok,
                .value = r.value.slice(),
                .views = views,
                .code = r.code.slice(),
                .message = r.message.slice(),
            }, ctx);
        }
    }

    fn cDrop(ud: ?*anyopaque) callconv(.c) void {
        const self: *PkgThunk = @ptrCast(@alignCast(ud orelse return));
        const on_drop = self.on_drop;
        const ctx = self.ctx;
        exact.allocator.destroy(self);
        if (on_drop) |f| f(ctx);
    }
};

const PkgSubThunk = struct {
    cb: PkgEventCb,
    on_drop: ?exact.DropCb,
    ctx: ?*anyopaque,

    fn cEvent(call: ?*exact.Call, ev_kind: i32, r: *const CPkgReply, ud: ?*anyopaque) callconv(.c) void {
        const self: *PkgSubThunk = @ptrCast(@alignCast(ud orelse return));
        const cb = self.cb;
        const ctx = self.ctx;
        const done = ev_kind != abi.PKG_EVENT_ITEM;
        if (done) exact.allocator.destroy(self);
        if (call) |c| {
            const arena = c.turnAllocator();
            const views = copyViews(arena, r.views, r.view_count);
            cb(c, ev_kind, .{
                .ok = r.ok,
                .value = r.value.slice(),
                .views = views,
                .code = r.code.slice(),
                .message = r.message.slice(),
            }, ctx);
        }
    }

    fn cDrop(ud: ?*anyopaque) callconv(.c) void {
        const self: *PkgSubThunk = @ptrCast(@alignCast(ud orelse return));
        const on_drop = self.on_drop;
        const ctx = self.ctx;
        exact.allocator.destroy(self);
        if (on_drop) |f| f(ctx);
    }
};

fn copyViews(alloc: std.mem.Allocator, ptr: ?[*]const exact.Bytes, count: usize) []const []const u8 {
    if (count == 0 or ptr == null) return &.{};
    const out = alloc.alloc([]const u8, count) catch return &.{};
    const src = ptr.?[0..count];
    for (src, 0..) |b, i| out[i] = b.slice();
    return out;
}

pub const packages = struct {
    pub const CEmptyFn = *const fn (*exact.Call, CPkgCb, ?exact.CDropCb, ?*anyopaque) callconv(.c) void;
    pub const CArgsFn = *const fn (
        *exact.Call,
        ?[*]const u8,
        usize,
        ?[*]const exact.Bytes,
        usize,
        CPkgCb,
        ?exact.CDropCb,
        ?*anyopaque,
    ) callconv(.c) void;
    pub const CSubFn = *const fn (
        *exact.Call,
        ?[*]const u8,
        usize,
        ?[*]const exact.Bytes,
        usize,
        CPkgEventCb,
        ?exact.CDropCb,
        ?*anyopaque,
    ) callconv(.c) u64;

    pub fn callEmptyC(c: *exact.Call, c_fn: CEmptyFn, ctx: ?*anyopaque, on_reply: PkgCb, on_drop: ?exact.DropCb) void {
        const t = exact.allocator.create(PkgThunk) catch @trap();
        t.* = .{ .cb = on_reply, .on_drop = on_drop, .ctx = ctx };
        c_fn(c, PkgThunk.cReply, PkgThunk.cDrop, t);
    }

    pub fn callArgsC(
        c: *exact.Call,
        c_fn: CArgsFn,
        args: []const u8,
        views: []const []const u8,
        ctx: ?*anyopaque,
        on_reply: PkgCb,
        on_drop: ?exact.DropCb,
    ) void {
        const t = exact.allocator.create(PkgThunk) catch @trap();
        t.* = .{ .cb = on_reply, .on_drop = on_drop, .ctx = ctx };
        const arena = c.turnAllocator();
        const cviews = arena.alloc(exact.Bytes, views.len) catch @trap();
        for (views, 0..) |v, i| cviews[i] = exact.Bytes.fromSlice(v);
        c_fn(
            c,
            if (args.len > 0) args.ptr else null,
            args.len,
            if (cviews.len > 0) cviews.ptr else null,
            cviews.len,
            PkgThunk.cReply,
            PkgThunk.cDrop,
            t,
        );
    }

    pub fn subscribeC(
        c: *exact.Call,
        c_fn: CSubFn,
        args: []const u8,
        views: []const []const u8,
        ctx: ?*anyopaque,
        on_event: PkgEventCb,
        on_drop: ?exact.DropCb,
    ) u64 {
        const t = exact.allocator.create(PkgSubThunk) catch @trap();
        t.* = .{ .cb = on_event, .on_drop = on_drop, .ctx = ctx };
        const arena = c.turnAllocator();
        const cviews = arena.alloc(exact.Bytes, views.len) catch @trap();
        for (views, 0..) |v, i| cviews[i] = exact.Bytes.fromSlice(v);
        return c_fn(
            c,
            if (args.len > 0) args.ptr else null,
            args.len,
            if (cviews.len > 0) cviews.ptr else null,
            cviews.len,
            PkgSubThunk.cEvent,
            PkgSubThunk.cDrop,
            t,
        );
    }

    pub fn call(
        c: *exact.Call,
        pkg: []const u8,
        op: []const u8,
        args: []const u8,
        views: []const []const u8,
        ctx: ?*anyopaque,
        on_reply: PkgCb,
        on_drop: ?exact.DropCb,
    ) void {
        const t = exact.allocator.create(PkgThunk) catch @trap();
        t.* = .{ .cb = on_reply, .on_drop = on_drop, .ctx = ctx };
        const arena = c.turnAllocator();
        const cviews = arena.alloc(exact.Bytes, views.len) catch @trap();
        for (views, 0..) |v, i| cviews[i] = exact.Bytes.fromSlice(v);
        exact_zig_package_call(
            c,
            if (pkg.len > 0) pkg.ptr else null,
            pkg.len,
            if (op.len > 0) op.ptr else null,
            op.len,
            if (args.len > 0) args.ptr else null,
            args.len,
            if (cviews.len > 0) cviews.ptr else null,
            cviews.len,
            PkgThunk.cReply,
            PkgThunk.cDrop,
            t,
        );
    }

    pub fn subscribe(
        c: *exact.Call,
        pkg: []const u8,
        ev: []const u8,
        args: []const u8,
        views: []const []const u8,
        ctx: ?*anyopaque,
        on_event: PkgEventCb,
        on_drop: ?exact.DropCb,
    ) u64 {
        const t = exact.allocator.create(PkgSubThunk) catch @trap();
        t.* = .{ .cb = on_event, .on_drop = on_drop, .ctx = ctx };
        const arena = c.turnAllocator();
        const cviews = arena.alloc(exact.Bytes, views.len) catch @trap();
        for (views, 0..) |v, i| cviews[i] = exact.Bytes.fromSlice(v);
        return exact_zig_package_subscribe(
            c,
            if (pkg.len > 0) pkg.ptr else null,
            pkg.len,
            if (ev.len > 0) ev.ptr else null,
            ev.len,
            if (args.len > 0) args.ptr else null,
            args.len,
            if (cviews.len > 0) cviews.ptr else null,
            cviews.len,
            PkgSubThunk.cEvent,
            PkgSubThunk.cDrop,
            t,
        );
    }

    pub fn unsubscribe(rt: *exact.Runtime, sub_id: u64) void {
        exact_zig_package_unsubscribe(rt, sub_id);
    }

    pub fn writeBytesRef(
        alloc: std.mem.Allocator,
        w: *slab.ValWriter,
        views: *std.ArrayList([]const u8),
        data: []const u8,
    ) !void {
        const idx = views.items.len;
        try views.append(alloc, data);
        const tag = try std.fmt.allocPrint(alloc, "@{d}", .{idx});
        try w.textVal(tag);
    }

    pub fn readBytesRef(
        rt: *exact.Runtime,
        alloc: std.mem.Allocator,
        r: *slab.ValReader,
        views: []const []const u8,
    ) ![]const u8 {
        const text = try r.readText();
        const cviews = try alloc.alloc(exact.Bytes, views.len);
        for (views, 0..) |v, i| cviews[i] = exact.Bytes.fromSlice(v);
        var out: exact.Bytes = .{};
        if (!exact_zig_pkg_resolve_bytes(
            rt,
            if (text.len > 0) text.ptr else null,
            text.len,
            if (cviews.len > 0) cviews.ptr else null,
            cviews.len,
            &out,
        )) return error.InvalidValue;
        return out.slice();
    }
};

// --- Platform main-thread handles ---
pub const platform = struct {
    pub const MainRunCb = *const fn (?*anyopaque, *const PlatformHandles) void;

    const MainSlot = struct {
        refs: std.atomic.Value(usize),
        run: MainRunCb,
        on_done: SvcCb,
        on_drop: ?exact.DropCb,
        ctx: ?*anyopaque,

        fn release(self: *MainSlot) void {
            if (self.refs.fetchSub(1, .acq_rel) == 1) {
                const on_drop = self.on_drop;
                const ctx = self.ctx;
                exact.allocator.destroy(self);
                if (on_drop) |f| f(ctx);
            }
        }

        fn cRun(ud: ?*anyopaque, h: ?*const PlatformHandles) callconv(.c) void {
            const self: *MainSlot = @ptrCast(@alignCast(ud orelse return));
            if (h) |handles| self.run(self.ctx, handles);
            self.release();
        }

        fn cDropCtx(ud: ?*anyopaque) callconv(.c) void {
            const self: *MainSlot = @ptrCast(@alignCast(ud orelse return));
            self.release();
        }

        fn cDone(call: ?*exact.Call, r: *const CSvcReply, ud: ?*anyopaque) callconv(.c) void {
            const self: *MainSlot = @ptrCast(@alignCast(ud orelse return));
            if (call) |c| {
                self.on_done(c, .{
                    .ok = r.ok,
                    .has_data = r.has_data,
                    .data = r.data.slice(),
                    .meta = r.meta.slice(),
                    .code = r.code.slice(),
                    .message = r.message.slice(),
                    .task_id = r.task_id,
                    .remaining_ms = if (r.has_remaining_ms) r.remaining_ms else null,
                }, self.ctx);
            }
            self.release();
        }
    };

    pub fn mainThread(
        call: *exact.Call,
        ctx: ?*anyopaque,
        run: MainRunCb,
        on_done: SvcCb,
        on_drop: ?exact.DropCb,
    ) void {
        const s = exact.allocator.create(MainSlot) catch @trap();
        s.* = .{
            .refs = std.atomic.Value(usize).init(2),
            .run = run,
            .on_done = on_done,
            .on_drop = on_drop,
            .ctx = ctx,
        };
        exact_zig_platform_main_thread(
            call,
            MainSlot.cRun,
            MainSlot.cDropCtx,
            s,
            MainSlot.cDone,
            MainSlot.cDropCtx,
            s,
        );
    }
};

// --- Streams to a screen ---
pub const stream = struct {
    pub fn openLatest(call: *exact.Call) void {
        exact_zig_stream_open(call, abi.STREAM_LATEST, 1);
    }

    pub fn openEvery(call: *exact.Call, capacity: u32) void {
        exact_zig_stream_open(call, abi.STREAM_EVERY, capacity);
    }

    pub fn emit(call: *exact.Call, val: anytype) void {
        const T = @TypeOf(val);
        if (comptime (@typeInfo(T) == .@"struct" and @hasDecl(T, "exact_is_table"))) {
            exact_zig_stream_emit_table(call, val.ref);
            return;
        }
        var buf: std.ArrayList(u8) = .empty;
        defer buf.deinit(exact.allocator);
        var w = slab.ValWriter{ .buf = &buf, .alloc = exact.allocator };
        slab.writeValue(&w, val) catch @trap();
        exact_zig_stream_emit(call, if (buf.items.len > 0) buf.items.ptr else null, buf.items.len);
    }

    pub fn emitBytes(call: *exact.Call, bytes: []const u8) void {
        exact_zig_stream_emit_bytes(call, if (bytes.len > 0) bytes.ptr else null, bytes.len);
    }

    pub fn end(call: *exact.Call) void {
        exact_zig_stream_end(call);
    }
};

// --- Resource waking / refresh ---
pub fn refresh(rt: *exact.Runtime, source: []const u8) void {
    exact_zig_refresh(rt, if (source.len > 0) source.ptr else null, source.len);
}

pub fn refreshAll(rt: *exact.Runtime) void {
    exact_zig_refresh_all(rt);
}
