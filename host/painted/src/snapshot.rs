//! A widget entry without a presenter (LLP 1126.003 D8): the entry's own
//! plan booted at one size, laid out by the kernel with this host's text,
//! and walked into the tree Android's `RemoteViews` draw (D2, `tree.rs`);
//! and the entry's refresh, run as Apple's extension runs it (LLP 1126 D3).
//!
//! The render endows no I/O, reads no store or secret, opens no delivery
//! and installs no presenter, painter, executor or hatch. Only the refresh
//! reads: the store as the app left it, and its requests through this
//! host's executor.

mod jni;
#[cfg(test)]
mod tests;
mod tree;

use crate::text::{Measurer, Shared, TextEngine};
use exact_kernel::{Kernel, Offer};
use exact_plan::Plan;
use exact_runner::{DataSource, Runner};
use std::path::Path;
use std::time::{Duration, Instant};

/// One widget entry's input: its plan (the bake's `plans/<kind>.plan`), its
/// kind, and the props and configuration a host supplies. Either left out
/// keeps what the bake compiled in: the row's preview, the defaults.
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    /// The entry's plan.
    pub plan: &'a [u8],
    /// The row's `kind`.
    pub kind: &'a str,
    /// The props, JSON of the row's props shape.
    pub props: Option<&'a [u8]>,
    /// A placement's chosen configuration, JSON.
    pub configuration: Option<&'a [u8]>,
}

/// The longest a refresh may take, boot included: WidgetKit's, which
/// Android takes too (LLP 1126.003 D5).
pub const REFRESH_BUDGET: Duration = Duration::from_millis(900);

/// The root font size a font scale of 1 gives, as the reader's (`presenter::device`).
const ROOT_FONT_SIZE: f64 = 16.0;

/// An entry booted and laid out at one size.
pub struct Session<D: DataSource> {
    runner: Runner<D>,
    text: Shared,
}

impl<D: DataSource> Session<D> {
    /// Boot `entry` at `size` (points, Android's dp) at `now` (ms since
    /// the epoch) under `font_scale`, with `assets` the app's asset
    /// directory (its declared faces and pictures), and lay it out. The
    /// viewer's locale and zone are the process's (`zone::launch_place`).
    pub fn boot(
        entry: Entry<'_>,
        data: D,
        assets: &Path,
        size: (f32, f32),
        now: f64,
        font_scale: f32,
    ) -> Result<Self, String> {
        Self::boot_with_assets(
            entry,
            data,
            &crate::image::Assets::embedded(assets.to_path_buf()),
            size,
            now,
            font_scale,
        )
    }

    fn boot_with_assets(
        entry: Entry<'_>,
        data: D,
        assets: &crate::image::Assets,
        size: (f32, f32),
        now: f64,
        font_scale: f32,
    ) -> Result<Self, String> {
        let plan = Plan::decode_snapshot(entry.plan, entry.kind)
            .map_err(|e| format!("widget {}: plan: {e:?}", entry.kind))?;
        let carried = exact_runner::entry::slots(&plan, entry.props, entry.configuration)?;
        link_grammars();
        let text = TextEngine::shared_for_assets(&plan, assets);
        if assets.take_refusal().is_some() {
            return Err("delivered cohort unavailable".into());
        }
        let kernel = Kernel::new(Box::new(Measurer(text.clone())));
        let launch = exact_runner::time::Launch {
            time: Some(exact_runner::time::WallTime {
                epoch_at_zero: now,
                utc_offset: crate::zone::local_offset_minutes(),
            }),
            place: crate::zone::launch_place(|key| std::env::var(key).ok()).ok(),
            ..exact_runner::time::Launch::NONE
        };
        let mut runner = exact_runner::time::launching_with(launch, || {
            Runner::boot_carrying(
                plan,
                data,
                kernel,
                &carried,
                exact_runner::Viewport::sized(size.0 as f64, size.1 as f64),
                "/",
            )
        })
        .map_err(|e| format!("widget {}: boot: {e:?}", entry.kind))?;
        if font_scale.is_finite() && font_scale > 0.0 && font_scale != 1.0 {
            runner
                .set_root_font_size(ROOT_FONT_SIZE * f64::from(font_scale))
                .map_err(|e| format!("widget {}: font scale: {e:?}", entry.kind))?;
        }
        for root in runner.roots() {
            runner
                .kernel_mut()
                .compute_layout(root, Offer::definite(size.0, size.1))
                .map_err(|e| format!("widget {}: layout: {e:?}", entry.kind))?;
        }
        Ok(Session { runner, text })
    }

    /// The laid-out entry as D2's snapshot tree, JSON.
    pub fn tree(&self) -> serde_json::Value {
        tree::walk(
            self.runner.kernel(),
            self.runner.plan(),
            &self.runner.roots(),
            &self.text,
        )
    }
}

/// Render `entry` at each of `sizes` at `now`: `{"appId"?, "sizes": [{"width",
/// "height", "root"}]}`.
pub fn render<D: DataSource>(
    entry: Entry<'_>,
    data: impl Fn() -> D,
    assets: &Path,
    sizes: &[(f32, f32)],
    now: f64,
    font_scale: f32,
) -> Result<String, String> {
    render_with_assets(
        entry,
        data,
        &crate::image::Assets::embedded(assets.to_path_buf()),
        sizes,
        now,
        font_scale,
    )
}

/// Render `entry` at each of `sizes` at `now` using an explicit asset resolver
/// (e.g. a cryptographically verified OTA cohort's [`DeliveredPlan::assets`]).
pub fn render_with_assets<D: DataSource>(
    entry: Entry<'_>,
    data: impl Fn() -> D,
    assets: &crate::image::Assets,
    sizes: &[(f32, f32)],
    now: f64,
    font_scale: f32,
) -> Result<String, String> {
    let mut out = Vec::with_capacity(sizes.len());
    let mut app_id = String::new();
    for &(width, height) in sizes {
        let session =
            Session::boot_with_assets(entry, data(), assets, (width, height), now, font_scale)?;
        if app_id.is_empty() && !session.runner.plan().app_id.is_empty() {
            app_id.clone_from(&session.runner.plan().app_id);
        }
        out.push(serde_json::json!({ "width": width, "height": height, "root": session.tree() }));
    }
    let mut envelope = serde_json::Map::new();
    if !app_id.is_empty() {
        envelope.insert("appId".into(), app_id.into());
    }
    envelope.insert("sizes".into(), serde_json::Value::Array(out));
    Ok(serde_json::Value::Object(envelope).to_string())
}

/// A failure as the JSON a widget call answers: `{"error": "…"}`.
pub fn error_json(message: &str) -> String {
    serde_json::json!({ "error": message }).to_string()
}

/// Bytes aligned as Hermes bytecode must be (`widgets_jni!`'s `app.hbc`).
#[repr(C, align(16))]
pub struct Aligned<B: ?Sized>(pub B);

/// The entry's TypeScript module, as its bake paired it with the entry's
/// plan (`app.module.json`'s receipt and `app.hbc`).
#[derive(Clone, Copy)]
pub struct Module<'a> {
    /// `app.module.json`.
    pub receipt: &'a str,
    /// `app.hbc`.
    pub bytecode: &'a [u8],
}

/// Run the entry's refresh at `now` (ms since the epoch) within `deadline`:
/// the timeline its refresh function returns, JSON (`[{date, props}]`). A
/// configured widget's refresh receives `entry.configuration`, or its defaults.
pub fn timeline<D: DataSource>(
    entry: Entry<'_>,
    data: D,
    module: Option<Module<'_>>,
    now: f64,
    deadline: Instant,
) -> Result<String, String> {
    if Instant::now() >= deadline {
        return Err("widget refresh timed out".into());
    }
    let plan = Plan::decode_snapshot(entry.plan, entry.kind)
        .map_err(|e| format!("widget {}: plan: {e:?}", entry.kind))?;
    link_grammars();
    let kernel = Kernel::new(Box::new(exact_kernel::MonospaceMeasurer::default()));
    let mut runner = Runner::boot(
        plan,
        data,
        kernel,
        // The refresh lays nothing out; a viewport must still be valid.
        exact_runner::Viewport::sized(1.0, 1.0),
        "/",
    )
    .map_err(|e| format!("widget {}: boot: {e:?}", entry.kind))?;
    let encoded = runner.plan().encode();
    let kind = runner.plan().snapshot_entry.clone();
    let data = runner.data();
    data.prepare_snapshot(
        module.map(|m| exact_runner::SnapshotModule {
            receipt: m.receipt,
            bytecode: m.bytecode,
            plan: &encoded,
            kind: &kind,
        }),
        deadline,
    )
    .map_err(|e| format!("snapshot module: {e:?}"))?;
    let app = data.app_id().to_owned();
    let grants = data.grants().to_owned();
    let roots = crate::picker::app_dirs(&app)
        .map_err(|e| format!("snapshot storage: {e:?}"))?
        .map(|(roots, _)| roots);
    if let Some([data_root, cache, temporary]) = roots.clone() {
        data.configure_storage(data_root, cache, temporary)
            .map_err(|e| format!("snapshot storage: {e:?}"))?;
    }
    // The module may run past the deadline in one step: its interrupt ends it.
    let interrupt = data.interrupt();
    let (cancel, wait) = std::sync::mpsc::channel::<()>();
    let watchdog = interrupt.map(|interrupt| {
        std::thread::spawn(move || {
            if wait
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .is_err()
            {
                interrupt.trigger();
            }
        })
    });
    // The store as the app left it, read only: a refresh writes nothing
    // (LLP 1126 D3, stage 1).
    let (snapshot, _) = crate::host::system::store_read(&app, &grants, false).unwrap_or_default();
    let mut executor: Option<crate::executor::Executor> = None;
    let result = runner.snapshot_timeline(
        now,
        entry.configuration,
        snapshot,
        deadline,
        |mut request, work| {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("widget refresh timed out".into());
            }
            let executor = executor.get_or_insert_with(|| {
                let executor = crate::executor::Executor::start(&grants);
                if let Some(roots) = roots.clone() {
                    executor.set_app_roots(roots);
                }
                executor
            });
            if request.continuation.is_none() {
                let ms = remaining.as_millis().clamp(1, u32::MAX as u128) as u32;
                request.timeout_ms = Some(request.timeout_ms.map_or(ms, |own| own.min(ms)));
            }
            let class = if work.is_none() && request.is_plain_http() {
                exact_runner::RequestClass::Read
            } else {
                exact_runner::RequestClass::Ordered
            };
            executor.run(
                exact_runner::RequestOut {
                    completion: None,
                    class,
                    ticket: 1,
                    target: "widget refresh".into(),
                    request,
                    forced: false,
                },
                work,
            )?;
            loop {
                executor.begin_pump();
                if let Some((_, outcome, _)) = executor.drain().into_iter().next() {
                    return Ok(outcome);
                }
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    executor.forget(|_| false);
                    return Err("widget refresh timed out".into());
                }
                wait_readable(executor, remaining);
            }
        },
    );
    drop(executor);
    let _ = cancel.send(());
    if let Some(watchdog) = watchdog {
        let _ = watchdog.join();
    }
    result
}

/// Wait until the executor's wake is readable or `limit` passes.
#[cfg(unix)]
fn wait_readable(executor: &crate::executor::Executor, limit: Duration) {
    let mut fd = libc::pollfd {
        fd: executor.fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let ms = limit.as_millis().clamp(1, i32::MAX as u128) as i32;
    // SAFETY: one valid pollfd, for the call's duration.
    #[allow(unsafe_code)]
    unsafe {
        libc::poll(&mut fd, 1, ms);
    }
}

#[cfg(not(unix))]
fn wait_readable(_: &crate::executor::Executor, limit: Duration) {
    std::thread::sleep(limit.min(Duration::from_millis(2)));
}

/// Maximum bytes read from a confined widget asset or `app:/` raster file.
pub const MAX_CONFINED_BYTES: u64 = 8 * 1024 * 1024;

/// Authenticated update policy baked into the binary (`compat.json` + embedded
/// `app.plan`), used by `:widgets` to cryptographically verify delivered OTA
/// envelopes before loading widget plans, TypeScript modules, or assets.
pub struct BakedUpdates(exact_update::Baked);

impl BakedUpdates {
    /// Parse and validate `compat.json` against the baked `app.plan`.
    pub fn from_compat(compat: &str, plan: &[u8]) -> Option<Self> {
        exact_update::Baked::from_compat(compat, plan)
            .ok()
            .map(Self)
    }
}

fn valid_rel_parts(rel: &str) -> Option<Vec<&str>> {
    if rel.is_empty() || rel.contains('\0') || rel.contains('\\') {
        return None;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.is_empty()
        || parts
            .iter()
            .any(|p| p.is_empty() || *p == "." || *p == ".." || *p == ".exact-staging")
    {
        return None;
    }
    Some(parts)
}

#[cfg(unix)]
struct DirHandle {
    fd: std::os::fd::OwnedFd,
}

#[cfg(not(unix))]
struct DirHandle {
    path: std::path::PathBuf,
}

#[cfg(unix)]
#[allow(unsafe_code)]
impl DirHandle {
    fn open_confined(base: &Path, segs: &[&str]) -> Option<Self> {
        use std::ffi::CString;
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        use std::os::unix::ffi::OsStrExt;

        let c_base = CString::new(base.as_os_str().as_bytes()).ok()?;
        let base_fd = unsafe {
            libc::open(
                c_base.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if base_fd < 0 {
            return None;
        }
        let mut dir = unsafe { OwnedFd::from_raw_fd(base_fd) };
        for seg in segs {
            let c_seg = CString::new(*seg).ok()?;
            let next = unsafe {
                libc::openat(
                    dir.as_raw_fd(),
                    c_seg.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
            if next < 0 {
                return None;
            }
            dir = unsafe { OwnedFd::from_raw_fd(next) };
        }
        Some(Self { fd: dir })
    }

    fn open_sub_dir(&self, seg: &str) -> Option<Self> {
        use std::ffi::CString;
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        let c_seg = CString::new(seg).ok()?;
        let next = unsafe {
            libc::openat(
                self.fd.as_raw_fd(),
                c_seg.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if next < 0 {
            return None;
        }
        Some(Self {
            fd: unsafe { OwnedFd::from_raw_fd(next) },
        })
    }

    fn open_file(&self, parts: &[&str], max_bytes: u64) -> Option<(std::fs::File, u64)> {
        use std::ffi::CString;
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        if parts.is_empty() {
            return None;
        }
        let (dirs, leaf) = parts.split_at(parts.len() - 1);
        let mut owned: Option<OwnedFd> = None;
        for seg in dirs {
            let parent_fd = owned
                .as_ref()
                .map_or_else(|| self.fd.as_raw_fd(), AsRawFd::as_raw_fd);
            let c_seg = CString::new(*seg).ok()?;
            let next = unsafe {
                libc::openat(
                    parent_fd,
                    c_seg.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
            if next < 0 {
                return None;
            }
            owned = Some(unsafe { OwnedFd::from_raw_fd(next) });
        }
        let parent_fd = owned
            .as_ref()
            .map_or_else(|| self.fd.as_raw_fd(), AsRawFd::as_raw_fd);
        let c_leaf = CString::new(leaf[0]).ok()?;
        let file_fd = unsafe {
            libc::openat(
                parent_fd,
                c_leaf.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
            )
        };
        if file_fd < 0 {
            return None;
        }
        let file = unsafe { std::fs::File::from_raw_fd(file_fd) };
        let meta = file.metadata().ok()?;
        if !meta.file_type().is_file() || meta.len() > max_bytes {
            return None;
        }
        Some((file, meta.len()))
    }

    fn has_entry_nofollow(&self, name: &str) -> bool {
        use std::ffi::CString;
        use std::os::fd::AsRawFd;
        let Ok(c_name) = CString::new(name) else {
            return true;
        };
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        unsafe {
            libc::fstatat(
                self.fd.as_raw_fd(),
                c_name.as_ptr(),
                &mut st,
                libc::AT_SYMLINK_NOFOLLOW,
            ) == 0
        }
    }
}

#[cfg(not(unix))]
impl DirHandle {
    fn open_confined(base: &Path, segs: &[&str]) -> Option<Self> {
        let base_meta = std::fs::symlink_metadata(base).ok()?;
        if !base_meta.file_type().is_dir() {
            return None;
        }
        let mut current = base.to_path_buf();
        for seg in segs {
            current.push(seg);
            if !std::fs::symlink_metadata(&current)
                .ok()?
                .file_type()
                .is_dir()
            {
                return None;
            }
        }
        Some(Self { path: current })
    }

    fn open_sub_dir(&self, seg: &str) -> Option<Self> {
        Self::open_confined(&self.path, &[seg])
    }

    fn open_file(&self, parts: &[&str], max_bytes: u64) -> Option<(std::fs::File, u64)> {
        if parts.is_empty() {
            return None;
        }
        let mut current = self.path.clone();
        for seg in parts {
            current.push(seg);
            if std::fs::symlink_metadata(&current)
                .ok()?
                .file_type()
                .is_symlink()
            {
                return None;
            }
        }
        let file = std::fs::File::open(&current).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.file_type().is_file() || meta.len() > max_bytes {
            return None;
        }
        Some((file, meta.len()))
    }

    fn has_entry_nofollow(&self, name: &str) -> bool {
        std::fs::symlink_metadata(self.path.join(name)).is_ok()
    }
}

impl DirHandle {
    fn read_file(&self, parts: &[&str], max_bytes: u64) -> Option<Vec<u8>> {
        use std::io::Read;
        let (file, len) = self.open_file(parts, max_bytes)?;
        let mut out = Vec::with_capacity(len.min(max_bytes) as usize);
        file.take(max_bytes.saturating_add(1))
            .read_to_end(&mut out)
            .ok()?;
        (out.len() as u64 <= max_bytes).then_some(out)
    }
}

/// Read a regular file at relative path `rel` strictly beneath `base`,
/// refusing symlinks at `base` and every traversed component via handle-based
/// `openat(..., O_NOFOLLOW)`, and refusing files larger than `max_bytes`.
pub fn read_confined(base: &Path, rel: &str, max_bytes: u64) -> Option<Vec<u8>> {
    let parts = valid_rel_parts(rel)?;
    DirHandle::open_confined(base, &[])?.read_file(&parts, max_bytes)
}

/// What every boot of this host links (`Host::boot_decoded`): the grammars
/// a style row may need, and the colours this host draws (sRGB).
fn link_grammars() {
    exact_kernel::style::wide::set_available(exact_color::Wide::in_srgb);
    exact_kernel::style::link_backdrop_filter();
    exact_kernel::style::link_segments();
    exact_kernel::style::link_wide_colors();
    exact_kernel::timeline::link();
}

/// One verified delivered generation's widget files, loaded together so a
/// partial generation never mixes with embedded bytes (LLP 1126.003 D8).
pub struct DeliveredCohort {
    /// `plans/<kind>.plan`.
    pub plan: Vec<u8>,
    /// `typescript/app.module.json` when the entry pairs a TypeScript module.
    pub receipt: Option<String>,
    /// `typescript/app.hbc` when the entry pairs a TypeScript module.
    pub bytecode: Option<Vec<u8>>,
}

impl DeliveredCohort {
    /// The cohort's paired TypeScript module, when both halves were loaded.
    pub fn module(&self) -> Option<Module<'_>> {
        Some(Module {
            receipt: self.receipt.as_deref()?,
            bytecode: self.bytecode.as_deref()?,
        })
    }
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

struct VerifiedOta {
    assets_dir: DirHandle,
    roster: std::collections::BTreeMap<String, (String, u64)>,
}

/// Walk from `store_root` (`noBackupFilesDir`) along `rel_gen_dir`
/// (`.../entries/<entry_sha>/assets`) using `openat(..., O_NOFOLLOW)` on every
/// component, then cryptographically authenticate `exact.json` (Ed25519
/// signature, stream identity, seq floor, and canonical envelope digest) and
/// `assets.json` against the binary's baked update policy (`baked`).
fn open_verified_ota(
    store_root: &Path,
    rel_gen_dir: &str,
    baked: &BakedUpdates,
) -> Option<VerifiedOta> {
    if !baked.0.store_linked {
        return None;
    }
    let segs = valid_rel_parts(rel_gen_dir)?;
    if segs.len() < 3 {
        return None;
    }
    let n = segs.len();
    if segs[n - 3] != "entries" || !is_sha256_hex(segs[n - 2]) || segs[n - 1] != "assets" {
        return None;
    }
    let entry_sha = segs[n - 2];
    let entry_dir = DirHandle::open_confined(store_root, &segs[..n - 1])?;
    let assets_dir = entry_dir.open_sub_dir("assets")?;

    let env_raw = entry_dir.read_file(&["exact.json"], exact_update::MAX_ENVELOPE_BYTES as u64)?;
    let mut envelope = exact_update::Envelope::parse(&env_raw).ok()?;
    if envelope.digest != entry_sha
        || envelope.app_id != baked.0.embedded.app_id
        || envelope.stream.compatibility_id != baked.0.embedded.compatibility_id
        || envelope.stream.channel != baked.0.embedded.channel
        || envelope
            .stream
            .app
            .as_ref()
            .is_some_and(|app| *app != baked.0.embedded.app_id)
        || envelope.stream.seq < baked.0.embedded.seq
    {
        return None;
    }
    baked.0.embedded.verify(&envelope).ok()?;

    let index = envelope.index.as_ref()?;
    if index.card.bytes > exact_update::MAX_ASSET_INDEX_BYTES as u64 {
        return None;
    }
    let index_raw = entry_dir.read_file(&["assets.json"], index.card.bytes)?;
    envelope.read_index(&index_raw).ok()?;

    let mut roster = std::collections::BTreeMap::new();
    for card in envelope.assets().ok()? {
        if roster
            .insert(card.name.clone(), (card.sha256.clone(), card.bytes))
            .is_some()
        {
            return None;
        }
    }
    Some(VerifiedOta { assets_dir, roster })
}

impl VerifiedOta {
    fn read_asset(&self, name: &str, max_bytes: u64) -> Option<Vec<u8>> {
        let (expected_sha, expected_bytes) = self.roster.get(name)?;
        if *expected_bytes > max_bytes {
            return None;
        }
        let parts = valid_rel_parts(name)?;
        let bytes = self.assets_dir.read_file(&parts, *expected_bytes)?;
        if bytes.len() as u64 != *expected_bytes
            || exact_update::sha256_hex(&bytes) != *expected_sha
        {
            return None;
        }
        Some(bytes)
    }

    fn verify_asset_streaming(&self, name: &str, max_bytes: u64) -> bool {
        use sha2::{Digest, Sha256};
        use std::io::Read;
        let Some((expected_sha, expected_bytes)) = self.roster.get(name) else {
            return false;
        };
        if *expected_bytes > max_bytes {
            return false;
        }
        let Some(parts) = valid_rel_parts(name) else {
            return false;
        };
        let Some((mut file, len)) = self.assets_dir.open_file(&parts, *expected_bytes) else {
            return false;
        };
        if len != *expected_bytes {
            return false;
        }
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 8192];
        let mut total = 0u64;
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    total = total.saturating_add(n as u64);
                    if total > *expected_bytes {
                        return false;
                    }
                    hasher.update(&buf[..n]);
                }
                Err(_) => return false,
            }
        }
        if total != *expected_bytes {
            return false;
        }
        let mut hex = String::with_capacity(64);
        for b in hasher.finalize() {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{b:02x}");
        }
        hex == *expected_sha
    }
}

/// Read one asset `rel` from a delivered OTA generation beneath `store_root` at
/// `rel_gen_dir`, authenticating the envelope against `baked`, verifying roster
/// membership and SHA-256 digest via handle-confined `openat(..., O_NOFOLLOW)`.
/// Unlisted, unsigned, or tampered files return `None` (honouring tombstones).
pub fn read_verified_ota_asset(
    store_root: &Path,
    rel_gen_dir: &str,
    rel: &str,
    max_bytes: u64,
    baked: &BakedUpdates,
) -> Option<Vec<u8>> {
    let ota = open_verified_ota(store_root, rel_gen_dir, baked)?;
    ota.read_asset(rel, max_bytes)
}

/// One verified delivered generation's widget plan paired with its
/// authenticated asset handle, so layout resolves declared fonts from the same
/// signed cohort rather than embedded assets.
pub struct DeliveredPlan {
    /// `plans/<kind>.plan`.
    pub plan: Vec<u8>,
    ota: std::sync::Arc<VerifiedOta>,
}

impl DeliveredPlan {
    /// Build a selected-generation asset resolver backed by this cohort's
    /// signed roster and handle-confined `openat(..., O_NOFOLLOW)` directory
    /// descriptor. Absent names are tombstones (`Ok(None)`) and never fall
    /// through to `embedded_root`; corrupt or tampered roster entries refuse
    /// the cohort.
    pub fn assets(&self, embedded_root: &Path) -> crate::image::Assets {
        let ota = std::sync::Arc::clone(&self.ota);
        let cache: std::sync::Mutex<
            std::collections::BTreeMap<String, Result<std::sync::Arc<[u8]>, String>>,
        > = std::sync::Mutex::new(std::collections::BTreeMap::new());
        let resolver: crate::image::AssetResolver = std::sync::Arc::new(move |name: &str| {
            let Some((expected_sha, expected_bytes)) = ota.roster.get(name) else {
                return Ok(None);
            };
            let mut resolved = cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(hit) = resolved.get(name) {
                return hit.clone().map(Some);
            }
            let read = (|| -> Result<std::sync::Arc<[u8]>, String> {
                if *expected_bytes > exact_update::MAX_FILE_BYTES as u64 {
                    return Err(format!("delivered asset `{name}` exceeds size limit"));
                }
                let parts = valid_rel_parts(name)
                    .ok_or_else(|| format!("invalid delivered asset name `{name}`"))?;
                let bytes = ota
                    .assets_dir
                    .read_file(&parts, *expected_bytes)
                    .ok_or_else(|| format!("delivered asset `{name}` could not be read"))?;
                if bytes.len() as u64 != *expected_bytes
                    || exact_update::sha256_hex(&bytes) != *expected_sha
                {
                    return Err(format!("delivered asset `{name}` digest mismatch"));
                }
                Ok(std::sync::Arc::from(bytes))
            })();
            resolved.insert(name.to_string(), read.clone());
            read.map(Some)
        });
        crate::image::Assets::selected(embedded_root.to_path_buf(), resolver)
    }
}

/// Load a widget's plan from a cryptographically verified delivered generation
/// beneath `store_root` at `rel_gen_dir` for rendering, authenticating the
/// envelope, plan, and any paired TypeScript module without retaining 32 MiB of
/// bytecode in RAM.
pub fn load_delivered_plan(
    store_root: &Path,
    rel_gen_dir: &str,
    kind: &str,
    needs_module: bool,
    baked: &BakedUpdates,
) -> Option<DeliveredPlan> {
    if !exact_plan::entry_identifier(kind) {
        return None;
    }
    let ota = open_verified_ota(store_root, rel_gen_dir, baked)?;
    // Never pair a delivered plan with the embedded Rust `$data` when the update carries a Rust module.
    if !needs_module
        && (ota.roster.keys().any(|k| k.starts_with("rust/"))
            || ota.assets_dir.has_entry_nofollow("rust"))
    {
        return None;
    }
    let plan = ota.read_asset(&format!("plans/{kind}.plan"), 32 << 20)?;
    if needs_module
        && (!ota.verify_asset_streaming("typescript/app.module.json", 1 << 20)
            || !ota.verify_asset_streaming("typescript/app.hbc", 32 << 20))
    {
        return None;
    }
    Some(DeliveredPlan {
        plan,
        ota: std::sync::Arc::new(ota),
    })
}

/// Load a widget's plan (and paired TypeScript module when `needs_module`) from
/// a cryptographically verified delivered generation beneath `store_root` at
/// `rel_gen_dir`. Returns `None` if the signed envelope, asset roster, or any
/// required file is missing, unsigned, unlisted, oversized, digest-mismatched,
/// or traverses a symlink.
pub fn load_delivered_cohort(
    store_root: &Path,
    rel_gen_dir: &str,
    kind: &str,
    needs_module: bool,
    baked: &BakedUpdates,
) -> Option<DeliveredCohort> {
    if !exact_plan::entry_identifier(kind) {
        return None;
    }
    let ota = open_verified_ota(store_root, rel_gen_dir, baked)?;
    if !needs_module
        && (ota.roster.keys().any(|k| k.starts_with("rust/"))
            || ota.assets_dir.has_entry_nofollow("rust"))
    {
        return None;
    }
    let plan = ota.read_asset(&format!("plans/{kind}.plan"), 32 << 20)?;
    if !needs_module {
        return Some(DeliveredCohort {
            plan,
            receipt: None,
            bytecode: None,
        });
    }
    let receipt_bytes = ota.read_asset("typescript/app.module.json", 1 << 20)?;
    let receipt = String::from_utf8(receipt_bytes).ok()?;
    let bytecode = ota.read_asset("typescript/app.hbc", 32 << 20)?;
    Some(DeliveredCohort {
        plan,
        receipt: Some(receipt),
        bytecode: Some(bytecode),
    })
}

static WIDGET_STATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

static WIDGET_REV_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static WIDGET_REVISION_DIRTY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether the most recent `note_widget_store_write()` failed to persist a fresh
/// revision marker (including direct secret-file writes outside `store_writer`).
pub(crate) fn widget_revision_dirty() -> bool {
    WIDGET_REVISION_DIRTY.load(std::sync::atomic::Ordering::Acquire)
}

fn widget_state_dir() -> Option<std::path::PathBuf> {
    let path = std::env::var_os("EXACT_WIDGET_STATE_DIR")?;
    if path.is_empty() {
        return None;
    }
    Some(std::path::PathBuf::from(path))
}

fn unique_revision_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::Ordering;
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = WIDGET_REV_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut rand_bytes = [0u8; 16];
    #[cfg(unix)]
    let got_urandom = {
        use std::io::Read;
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut rand_bytes))
            .is_ok()
    };
    #[cfg(not(unix))]
    let got_urandom = false;
    if !got_urandom {
        let mut h1 = std::collections::hash_map::RandomState::new().build_hasher();
        h1.write_u128(nanos);
        h1.write_u64(seq);
        h1.write_u32(std::process::id());
        let a = h1.finish().to_le_bytes();
        let mut h2 = std::collections::hash_map::RandomState::new().build_hasher();
        h2.write_u64(seq.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let b = h2.finish().to_le_bytes();
        rand_bytes[..8].copy_from_slice(&a);
        rand_bytes[8..].copy_from_slice(&b);
    }
    let mut hex = String::with_capacity(32);
    for b in rand_bytes {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("{nanos}-{seq}-{hex}")
}

fn write_widget_atomic(dir: &Path, name: &str, bytes: &[u8]) -> bool {
    use std::io::Write;
    let target = dir.join(name);
    let fail_closed = || {
        // Truncate/create a 0-byte marker rather than deleting it: `:widgets` treats a missing file as `""`
        // (which can match a cached `""` timeline), whereas a present 0-byte file parses as `null` (fail-closed).
        let _ = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&target);
    };
    if std::fs::create_dir_all(dir).is_err() {
        fail_closed();
        return false;
    }
    let tmp = dir.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        WIDGET_REV_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    for attempt in 0..2 {
        let wrote = std::fs::File::create(&tmp).and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        });
        if wrote.is_ok() && std::fs::rename(&tmp, &target).is_ok() {
            return true;
        }
        let _ = std::fs::remove_file(&tmp);
        if attempt == 1 {
            eprintln!("exact: failed to write widget state file {name}");
        }
    }
    fail_closed();
    false
}

fn write_widget_store_marker(dir: &Path, track_dirty: bool) -> bool {
    let _guard = WIDGET_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let token = unique_revision_token();
    let ok = write_widget_atomic(dir, "store-generation", token.as_bytes());
    if track_dirty {
        WIDGET_REVISION_DIRTY.store(!ok, std::sync::atomic::Ordering::Release);
    }
    ok
}

/// Record a store/storage/secret persistence event in `dir`: writes a fresh,
/// globally unique non-repeating `store-generation` token so `:widgets` expires
/// older cached timelines and never collides after marker loss or corruption.
#[cfg(test)]
pub(crate) fn note_widget_store_write_in(dir: &Path) -> bool {
    write_widget_store_marker(dir, false)
}

/// Record that the app persisted a store, secret, or `storage.fs` mutation
/// readable by widget refreshes. Returns `true` if updated or unconfigured.
pub(crate) fn note_widget_store_write() -> bool {
    match widget_state_dir() {
        Some(dir) => write_widget_store_marker(&dir, true),
        None => {
            let _guard = WIDGET_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            WIDGET_REVISION_DIRTY.store(false, std::sync::atomic::Ordering::Release);
            true
        }
    }
}

/// Publish the verified delivered generation directory to `dir/generation.json`
/// (skipping rewrites when unchanged), or remove it when reverting to embedded.
pub(crate) fn publish_widget_generation_in(dir: &Path, generation_dir: Option<&Path>, apk: &str) {
    let _guard = WIDGET_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let target = dir.join("generation.json");
    match generation_dir {
        Some(gen_dir) => {
            let payload = serde_json::json!({
                "dir": gen_dir.to_string_lossy(),
                "apk": apk,
            })
            .to_string();
            if std::fs::read_to_string(&target).ok().as_deref() == Some(payload.as_str()) {
                return;
            }
            let _ = write_widget_atomic(dir, "generation.json", payload.as_bytes());
        }
        None => {
            if target.exists() {
                let _ = std::fs::remove_file(&target);
            }
        }
    }
}

/// Publish the blessed delivered generation directory to `:widgets`, or clear
/// it when rolling back to the embedded APK cohort.
pub(crate) fn publish_widget_generation(generation_dir: Option<&Path>) {
    let Some(dir) = widget_state_dir() else {
        return;
    };
    let apk = std::env::var("EXACT_WIDGET_APK_COHORT").unwrap_or_default();
    publish_widget_generation_in(&dir, generation_dir, &apk);
}
