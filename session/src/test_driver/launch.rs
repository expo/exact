//! The settings, date, zone and locale an authored test launches with.
use contract_syntax::{Span, Step};
use exact_core_engine::CoreEngine;
use exact_origin_state::time::WallTime;
use exact_plan::{Plan, SlotsId, Value, WINDOW_STATE_LIMIT};
use exact_plan_observe::{
    decode, not_saved, restore, restore_windows, save, windows_bytes, PERSIST_LIMIT,
};
use std::{collections::HashMap, sync::Mutex};

/// One store per authored test, shared across reloads.
#[derive(Default)]
pub struct Settings {
    windows: bool,
    keeps_window: bool,
    android: bool,
    values: Mutex<HashMap<String, Saved>>,
    /// The `restore` states that `stored` names, in the order of the lines.
    seeds: Mutex<Vec<Seed>>,
    /// What the host has saved of the window's `restore` states.
    window: Mutex<Option<String>>,
}

struct Seed {
    name: String,
    text: String,
    at: String,
}

enum Saved {
    Json(String),
    Windows(Vec<u8>),
}

impl Settings {
    pub(super) fn new(platform: Option<&str>) -> Self {
        Self {
            windows: platform == Some("windows"),
            keeps_window: keeps_window(platform),
            android: platform == Some("android"),
            ..Self::default()
        }
    }

    /// Give a window that opened its `restore` states: those from before a reload, or else those
    /// that `stored` names.
    pub(crate) fn open(
        &self,
        engine: &mut (impl crate::Carries + crate::Resolved),
    ) -> Result<(), String> {
        if let Some(record) = self.window.lock().unwrap().take() {
            engine.restore_window(&record);
        }
        let seeds = std::mem::take(&mut *self.seeds.lock().unwrap());
        if seeds.is_empty() {
            return Ok(());
        }
        let read = engine.read_engine();
        let plan = read.plan();
        let mut lengths = self.android.then(|| activity_lengths(read));
        let mut writes = Vec::new();
        for Seed { name, text, at } in &seeds {
            let mut slots = plan.restoration_state.iter().map(|row| row.slot);
            let row = slots.position(|slot| plan.str(plan.slot(slot).name) == name);
            let row = row.expect("`stored` names a `restore` state");
            if let Some(lengths) = &mut lengths {
                lengths[row] = name.len() + "=\n".len() + text.len();
                if lengths.iter().sum::<usize>() > WINDOW_STATE_LIMIT {
                    return Err(format!("{at} takes the window's `restore` states over {WINDOW_STATE_LIMIT} bytes. An Android activity saves none of them then. All of them share the limit with their names and a header"));
                }
            }
            let slot = plan.restoration_state[row].slot;
            writes.extend(restore(plan, plan.slot(slot).ty, text.as_bytes()).map(|v| (slot, v)));
        }
        engine.settle_window(writes);
        Ok(())
    }

    /// Save the `restore` states after a turn, as the host does.
    pub(crate) fn save_window(&self, engine: &CoreEngine) {
        if !self.keeps_window || !engine.plan().has_restoration_state() {
            return;
        }
        let record = engine.window_record();
        let mut window = self.window.lock().unwrap();
        *window = if self.android {
            record.filter(|_| activity_lengths(engine).iter().sum::<usize>() <= WINDOW_STATE_LIMIT)
        } else {
            record.map(|record| tab_record(engine.plan(), &record, window.as_deref()))
        };
    }

    // `stored` can reproduce historical data the app can no longer write.
    pub(super) fn seed(&self, name: &str, text: String, restored_at: Option<String>) {
        if let Some(at) = restored_at {
            let mut seeds = self.seeds.lock().unwrap();
            seeds.retain(|seed| seed.name != name);
            let name = name.into();
            return seeds.push(Seed { name, text, at });
        }
        self.values
            .lock()
            .unwrap()
            .insert(name.into(), Saved::Json(text));
    }
}

impl exact_core_plan::RootSettings for Settings {
    fn load(&self, plan: &Plan, id: SlotsId) -> Option<Value> {
        let row = plan.slot(id);
        let values = self.values.lock().unwrap();
        match values.get(plan.str(row.name))? {
            Saved::Json(text) => restore(plan, row.ty, text.as_bytes()),
            Saved::Windows(bytes) => restore_windows(plan, row.ty, bytes),
        }
    }

    fn save(&self, plan: &Plan, id: SlotsId, value: &Value) {
        let row = plan.slot(id);
        let name = plan.str(row.name);
        let mut kept = self.values.lock().unwrap();
        let saved = if self.windows {
            let bytes = windows_bytes(plan, row.ty, value);
            if bytes.len() > PERSIST_LIMIT {
                let limit = PERSIST_LIMIT / 1024;
                return eprintln!("Exact did not save {name}. The next start reads the last saved value. Keep the binary value within {limit} KiB on Windows.");
            }
            Saved::Windows(bytes)
        } else {
            let Some(text) = save(plan, row.ty, value) else {
                return eprintln!("{}", not_saved(name));
            };
            Saved::Json(text)
        };
        kept.insert(name.into(), saved);
    }

    fn forget(&self, plan: &Plan, id: SlotsId, _: &Value) {
        let name = plan.str(plan.slot(id).name);
        self.values.lock().unwrap().remove(name);
    }
}

/// How many bytes each `restore` state takes in the record that an Android activity saves, and
/// last the header. An app without `forget` also saves the states that nobody chose.
fn activity_lengths(engine: &CoreEngine) -> Vec<usize> {
    let plan = engine.plan();
    let record = engine.window_record().unwrap_or_default();
    let mut lines = record.split_inclusive('\n').map(str::len);
    let header = format!("EXWS1 {} ", engine.seen_auth_epoch()).len();
    let header = header + lines.next().unwrap_or_default();
    let forgets = exact_core_plan::calls_command(plan, exact_plan::FORGET);
    let rows = plan.restoration_state.iter().zip(lines);
    let mut lengths: Vec<_> = rows
        .map(|(row, line)| {
            if forgets || line > 1 {
                return line;
            }
            let name = plan.str(plan.slot(row.slot).name);
            let mut text = format!("{name}=\n");
            exact_plan_observe::encode(engine.slot_by_name(name).expect("a root state"), &mut text);
            text.len()
        })
        .collect();
    lengths.push(header);
    lengths
}

/// What a browser tab has after a turn that left `record`. It does not save a value that is too
/// long, so the one that it saved `before` stays while the values belong to the same account.
fn tab_record(plan: &Plan, record: &str, before: Option<&str>) -> String {
    let mut lines = record.split_inclusive('\n');
    let scope = lines.next().unwrap_or_default();
    let before = before.and_then(|text| text.strip_prefix(scope));
    let mut before = before.unwrap_or_default().split_inclusive('\n');
    let mut kept = scope.to_owned();
    for (row, line) in plan.restoration_state.iter().zip(lines) {
        let saved = before.next().unwrap_or("\n");
        let value = line.strip_prefix(plan.str(plan.slot(row.slot).name));
        let value = value.and_then(|text| text.strip_prefix('='));
        let fits = value.is_none_or(|text| text.len() - 1 <= WINDOW_STATE_LIMIT);
        kept.push_str(if fits { line } else { saved });
    }
    kept
}

/// Whether `name` is a root state declared `restore`.
pub(super) fn restored(plan: &Plan, name: &str) -> bool {
    let mut rows = plan.restoration_state.iter();
    rows.any(|row| plan.str(plan.slot(row.slot).name) == name)
}

/// Why a window of this app on `platform` opens without a value for its `restore` states.
pub(super) fn starts_empty(plan: &Plan, platform: Option<&str>) -> Option<String> {
    if !keeps_window(platform) {
        let host = platform.unwrap_or_default();
        return Some(format!("sets a `restore` state, which starts from its declared value on {host}. Remove the line"));
    }
    let mut sources = plan.sources.iter();
    let account = sources.any(|row| exact_plan::is_account_source(plan.str(row.name)));
    account.then(|| "sets a `restore` state, which this app keeps for the signed-in account. Remove the line and sign in first".into())
}

/// Whether a window has its `restore` states again after a reload: a browser tab and an Android
/// activity have, and so has a test for no platform.
fn keeps_window(platform: Option<&str>) -> bool {
    matches!(platform, None | Some("web" | "android"))
}

pub fn stored(plan: &Plan, name: &str, value: &str, at: &str) -> Result<String, String> {
    let restored = restored(plan, name);
    let limit = if restored {
        WINDOW_STATE_LIMIT
    } else {
        PERSIST_LIMIT
    };
    let row = plan
        .slots
        .iter()
        .find(|s| (s.persist || restored) && s.owner.is_none() && plan.str(s.name) == name)
        .ok_or_else(|| format!("{at} needs a root state declared with `persist` or `restore`"))?;
    let Some(decoded) = decode(plan, row.ty, value.as_bytes()) else {
        let ty = plan.str(plan.type_(row.ty).name);
        return Err(format!("{at} needs a value of type {ty}"));
    };
    if !decoded.conforms(plan, row.ty) {
        let why = exact_plan::mismatch(plan, &decoded, row.ty);
        return Err(format!("{at}: {why}"));
    }
    save(plan, row.ty, &decoded)
        .filter(|text| text.len() <= limit)
        .ok_or_else(|| format!("{at} exceeds {limit} bytes"))
}

pub(crate) fn time(launch: &[Step]) -> Result<Option<(WallTime, String)>, (Span, String)> {
    use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
    let (mut epoch, mut zone) = (None, None);
    let (mut epoch_at, mut zone_at) = (None, None);
    for step in launch {
        match step {
            Step::Epoch { value, span } => {
                epoch = Some(value.as_str());
                epoch_at = Some(*span);
            }
            Step::TimeZone { zone: name, span } => {
                zone = Some(name.as_str());
                zone_at = Some(*span);
            }
            _ => {}
        }
    }
    let (Some(at), Some(zone_at)) = (epoch_at.or(zone_at), zone_at.or(epoch_at)) else {
        return Ok(None);
    };
    let value = epoch.unwrap_or("0");
    let instant = match value {
        "now" => Some(DateTime::<Utc>::from(std::time::SystemTime::now())),
        _ if value.contains('T') => value.parse().ok(),
        _ if value.contains('-') => value
            .parse::<NaiveDate>()
            .ok()
            .map(|d| d.and_time(NaiveTime::MIN).and_utc()),
        _ => value.parse().ok().and_then(DateTime::from_timestamp_millis),
    }
    .filter(|t| t.timestamp_millis() >= 0)
    .ok_or_else(|| (at, format!("invalid test epoch {value:?}")))?;
    wall_time(instant.timestamp_millis() as f64, zone.unwrap_or("UTC"))
        .map(Some)
        .map_err(|why| (zone_at, why))
}

/// Admit the BCP 47 shape a device host accepts. The app resolves the tag to its own tables.
pub(crate) fn locale(launch: &[Step]) -> Result<Option<String>, (Span, String)> {
    let mut locale = None;
    for step in launch {
        let Step::Locale { tag, span } = step else {
            continue;
        };
        let (language, _) = tag.split_once('-').unwrap_or((tag, ""));
        let valid = tag.len() <= 64
            && language.len() >= 2
            && language.bytes().all(|b| b.is_ascii_alphabetic())
            && tag.split('-').all(|part| {
                (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
            });
        if !valid {
            return Err((
                *span,
                format!("invalid locale {tag:?}. Use a BCP 47 tag, as \"fr-FR\""),
            ));
        }
        locale = Some(tag.clone());
    }
    Ok(locale)
}

pub(super) fn wall_time(epoch_at_zero: f64, name: &str) -> Result<(WallTime, String), String> {
    let instant = chrono::DateTime::from_timestamp_millis(epoch_at_zero as i64)
        .ok_or("the test clock is outside the supported date range")?;
    let zone = tzdb::tz_by_name(name).ok_or_else(|| format!("unknown time zone {name:?}"))?;
    let local = zone
        .find_local_time_type(instant.timestamp())
        .map_err(|_| "the test clock is outside the supported date range")?;
    let utc_offset = f64::from(local.ut_offset()) / 60.0;
    let time = WallTime {
        epoch_at_zero,
        utc_offset,
    };
    Ok((time, name.into()))
}
