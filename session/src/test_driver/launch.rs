use super::*;
use exact_origin_state::time::Place;
use exact_plan_observe::{decode, PERSIST_LIMIT};

pub fn stored(plan: &Plan, name: &str, value: &str, at: &str) -> Result<String, String> {
    let row = plan
        .slots
        .iter()
        .find(|s| s.persist && s.owner.is_none() && plan.str(s.name) == name)
        .ok_or_else(|| format!("{at} needs a root state declared with `persist`"))?;
    let Some(decoded) = decode(plan, row.ty, value.as_bytes()) else {
        let ty = plan.str(plan.type_(row.ty).name);
        return Err(format!("{at} needs a value of type {ty}"));
    };
    if !decoded.conforms(plan, row.ty) {
        let why = exact_plan::mismatch(plan, &decoded, row.ty);
        return Err(format!("{at}: {why}"));
    }
    save(plan, row.ty, &decoded).ok_or_else(|| format!("{at} exceeds {PERSIST_LIMIT} bytes"))
}

pub(crate) fn launch_time(launch: &[Step]) -> Result<Option<(WallTime, Place)>, (Span, String)> {
    use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
    let (mut epoch, mut zone, mut locale) = (None, None, None);
    let mut at = launch.first().map(Step::span);
    let mut zone_at = None;
    for step in launch {
        match step {
            Step::Epoch { value, span } => {
                epoch = Some(value.as_str());
                at = Some(*span);
            }
            Step::TimeZone { zone: name, span } => {
                zone = Some(name.as_str());
                zone_at = Some(*span);
            }
            Step::Locale { tag, span } => {
                if tag.is_empty() || !exact_plan::strings::valid_preference(tag) {
                    return Err((*span, format!("invalid test locale {tag:?}")));
                }
                locale = Some(tag);
            }
            _ => {}
        }
    }
    if epoch.is_none() && zone.is_none() && locale.is_none() {
        return Ok(None);
    }
    let at = at.unwrap();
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
    let mut place = Place::default();
    if let Some(tag) = locale {
        place.locale.clone_from(tag);
    }
    if let Some(zone) = zone {
        place.time_zone = zone.into();
    }
    wall_time(instant.timestamp_millis() as f64, place)
        .map(Some)
        .map_err(|why| (zone_at.unwrap_or(at), why))
}

pub(super) fn wall_time(epoch_at_zero: f64, place: Place) -> Result<(WallTime, Place), String> {
    let name = &place.time_zone;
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
    Ok((time, place))
}
