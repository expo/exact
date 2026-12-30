//! The Caltrain corridor schedule model: stations, haversine distance,
//! clock-face departures, station search, and the widget timeline.
//!
//! Deterministic: no clock, no randomness. Departure times are minutes past
//! midnight UTC turned into epoch milliseconds on a fixed day.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// One station on the corridor.
#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    /// Short id.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// Fare zone.
    pub zone: u8,
    /// Latitude.
    pub lat: f64,
    /// Longitude.
    pub lon: f64,
    /// Minutes from San Francisco on a local, for schedule generation.
    pub offset_min: f64,
}

/// Station record with distance from a caller-supplied location.
#[derive(Debug, Clone, PartialEq)]
pub struct StationRow {
    /// Short id.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// Fare zone.
    pub zone: u8,
    /// Rounded distance in meters.
    pub distance: f64,
}

/// One scheduled train departure.
#[derive(Debug, Clone, PartialEq)]
pub struct DepartureRow {
    /// Stable departure identifier.
    pub id: String,
    /// Train number.
    pub train: i64,
    /// Service tier name.
    pub service: &'static str,
    /// Terminus display name.
    pub headsign: &'static str,
    /// Departure timestamp in epoch milliseconds.
    pub at: f64,
}

/// One dated entry in the Next Trains widget timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineEntry {
    /// Timestamp when this entry takes effect, in epoch milliseconds.
    pub date: f64,
    /// Station name shown on the widget.
    pub station: &'static str,
    /// Upcoming departures at `date`.
    pub departures: Vec<DepartureRow>,
}

/// Why `board` could not answer a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardError {
    /// Invalid direction or non-finite timestamp.
    BadArguments(&'static str),
    /// Station id not on the corridor.
    UnknownStation(String),
}

/// The corridor, north to south (a slice; the real one has ~31).
pub const STATIONS: &[Station] = &[
    Station {
        id: "sf",
        name: "San Francisco",
        zone: 1,
        lat: 37.7765,
        lon: -122.3947,
        offset_min: 0.0,
    },
    Station {
        id: "22nd",
        name: "22nd Street",
        zone: 1,
        lat: 37.7573,
        lon: -122.3920,
        offset_min: 5.0,
    },
    Station {
        id: "millbrae",
        name: "Millbrae",
        zone: 2,
        lat: 37.6003,
        lon: -122.3868,
        offset_min: 20.0,
    },
    Station {
        id: "sanmateo",
        name: "San Mateo",
        zone: 2,
        lat: 37.5680,
        lon: -122.3240,
        offset_min: 27.0,
    },
    Station {
        id: "redwood",
        name: "Redwood City",
        zone: 3,
        lat: 37.4855,
        lon: -122.2310,
        offset_min: 38.0,
    },
    Station {
        id: "paloalto",
        name: "Palo Alto",
        zone: 3,
        lat: 37.4436,
        lon: -122.1647,
        offset_min: 45.0,
    },
    Station {
        id: "mv",
        name: "Mountain View",
        zone: 4,
        lat: 37.3947,
        lon: -122.0763,
        offset_min: 52.0,
    },
    Station {
        id: "sunnyvale",
        name: "Sunnyvale",
        zone: 4,
        lat: 37.3784,
        lon: -122.0312,
        offset_min: 57.0,
    },
    Station {
        id: "sj",
        name: "San Jose Diridon",
        zone: 4,
        lat: 37.3297,
        lon: -121.9023,
        offset_min: 70.0,
    },
];

/// The fixed day departures are placed on: 2026-08-28 00:00 UTC, in ms.
pub const DAY_START_MS: f64 = 1_787_875_200_000.0;

/// The seeded location when the host has none: Mountain View's platform.
pub const DEFAULT_LOCATION: (f64, f64) = (37.3947, -122.0763);

/// Service tiers, on a clock-face pattern.
const SERVICES: &[(&str, f64, f64)] = &[
    ("Local", 5.0, 1.0),
    ("Limited", 25.0, 0.8),
    ("Express", 45.0, 0.6),
];

/// Validate a latitude/longitude pair.
pub fn check_location(lat: f64, lon: f64) -> Result<(f64, f64), &'static str> {
    if lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
    {
        Ok((lat, lon))
    } else {
        Err("location")
    }
}

/// Look up a corridor station by id.
pub fn station_by_id(id: &str) -> Option<&'static Station> {
    STATIONS.iter().find(|s| s.id == id)
}

/// Great-circle distance in meters (haversine).
pub fn distance_m(a: (f64, f64), b: (f64, f64)) -> f64 {
    let r = 6_371_000.0;
    let (lat1, lon1) = (a.0.to_radians(), a.1.to_radians());
    let (lat2, lon2) = (b.0.to_radians(), b.1.to_radians());
    let dlat = lat2 - lat1;
    let dlon = lon2 - lon1;
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * r * h.sqrt().asin()
}

fn station_row(s: &Station, location: (f64, f64)) -> StationRow {
    StationRow {
        id: s.id,
        name: s.name,
        zone: s.zone,
        distance: distance_m(location, (s.lat, s.lon)).round(),
    }
}

/// All stations on the corridor with distance from `location`.
pub fn stations(location: (f64, f64)) -> Vec<StationRow> {
    STATIONS.iter().map(|s| station_row(s, location)).collect()
}

/// The `count` stations nearest to `location`.
pub fn nearest(location: (f64, f64), count: f64) -> Result<Vec<StationRow>, &'static str> {
    if !count.is_finite() || count.fract() != 0.0 || !(0.0..=STATIONS.len() as f64).contains(&count)
    {
        return Err("count");
    }
    let count = count as usize;
    let mut all: Vec<&Station> = STATIONS.iter().collect();
    all.sort_by(|a, b| {
        distance_m(location, (a.lat, a.lon))
            .partial_cmp(&distance_m(location, (b.lat, b.lon)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(all
        .into_iter()
        .take(count)
        .map(|s| station_row(s, location))
        .collect())
}

/// One station with distance from `location`.
pub fn station(id: &str, location: (f64, f64)) -> Option<StationRow> {
    station_by_id(id).map(|s| station_row(s, location))
}

/// Stations whose name contains `query` (case-insensitive).
pub fn search(query: &str, location: (f64, f64)) -> Vec<StationRow> {
    let q = query.to_lowercase();
    STATIONS
        .iter()
        .filter(|s| s.name.to_lowercase().contains(&q))
        .map(|s| station_row(s, location))
        .collect()
}

/// Departures from `s` heading `direction` ("north" or "south"), the whole
/// day, ordered by time.
pub fn departures(s: &Station, direction: &str) -> Vec<DepartureRow> {
    let mut out = Vec::new();
    let terminus = if direction == "north" {
        STATIONS.first()
    } else {
        STATIONS.last()
    };
    if terminus.is_some_and(|t| t.id == s.id) {
        return Vec::new();
    }
    let sign = if direction == "north" { -1.0 } else { 1.0 };
    for (si, (service, every, speed)) in SERVICES.iter().enumerate() {
        let mut minute = 5.0 * 60.0 + si as f64 * 7.0;
        let mut n = 0;
        while minute < 23.0 * 60.0 {
            let at = minute + sign * s.offset_min * speed;
            if (0.0..24.0 * 60.0).contains(&at) {
                let train =
                    100 + si as i64 * 100 + n * 2 + if direction == "north" { 1 } else { 0 };
                let headsign = if direction == "north" {
                    "San Francisco"
                } else {
                    "San Jose"
                };
                out.push((
                    at,
                    DepartureRow {
                        id: format!("{}-{}-{train}", s.id, direction),
                        train,
                        service,
                        headsign,
                        at: DAY_START_MS + at * 60_000.0,
                    },
                ));
            }
            minute += every * 6.0;
            n += 1;
        }
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|(_, row)| row).collect()
}

/// Departures from station `id` heading `direction` at or after `now_ms`.
pub fn board(id: &str, direction: &str, now_ms: f64) -> Result<Vec<DepartureRow>, BoardError> {
    if direction != "north" && direction != "south" {
        return Err(BoardError::BadArguments("direction"));
    }
    if !now_ms.is_finite() {
        return Err(BoardError::BadArguments("argument 2"));
    }
    let s = station_by_id(id).ok_or_else(|| BoardError::UnknownStation(id.to_owned()))?;
    Ok(departures(s, direction)
        .into_iter()
        .filter(|d| d.at >= now_ms)
        .collect())
}

/// Dated widget timeline for Mountain View starting at `now_ms`.
pub fn next_trains(now_ms: f64) -> Result<Vec<TimelineEntry>, &'static str> {
    if !now_ms.is_finite() {
        return Err("argument 0");
    }
    const DAY: f64 = 86_400_000.0;
    let today = now_ms.div_euclid(DAY) * DAY;
    let mv = station_by_id("mv").expect("fixture station");
    let mut trains = Vec::new();
    for day in [today, today + DAY] {
        for direction in ["north", "south"] {
            for mut dep in departures(mv, direction) {
                dep.at = dep.at - DAY_START_MS + day;
                if dep.at >= now_ms {
                    trains.push((dep.at, dep));
                }
            }
        }
    }
    trains.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut dates = vec![now_ms];
    dates.extend(trains.iter().map(|(at, _)| at + 1.0));
    dates.dedup();
    Ok(dates
        .into_iter()
        .take(20)
        .map(|date| {
            let departures = trains
                .iter()
                .filter(|(at, _)| *at >= date)
                .take(2)
                .map(|(_, dep)| dep.clone())
                .collect();
            TimelineEntry {
                date,
                station: mv.name,
                departures,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_validates_domains_and_filters_departed_trains() {
        assert!(check_location(91.0, 0.0).is_err());
        assert!(check_location(f64::NAN, 0.0).is_err());
        assert!(check_location(0.0, 181.0).is_err());
        for bad in [-1.0, 1.5, f64::INFINITY, 10.0] {
            assert!(nearest((0.0, 0.0), bad).is_err());
        }
        assert_eq!(
            board("mv", "east", DAY_START_MS),
            Err(BoardError::BadArguments("direction"))
        );
        assert_eq!(
            board("mv", "north", f64::NAN),
            Err(BoardError::BadArguments("argument 2"))
        );
        let now = DAY_START_MS + 12.0 * 60.0 * 60_000.0;
        let rows = board("mv", "north", now).unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|d| d.at >= now));
        assert!(board("mv", "north", DAY_START_MS + 24.0 * 60.0 * 60_000.0)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn widget_timeline_returns_twenty_increasing_entries_of_upcoming_trains() {
        let now = DAY_START_MS + 9.0 * 3_600_000.0;
        let entries = next_trains(now).unwrap();
        assert_eq!(entries.len(), 20);
        let mut previous = now - 1.0;
        for entry in entries {
            assert!(entry.date > previous);
            previous = entry.date;
            assert_eq!(entry.station, "Mountain View");
            assert_eq!(entry.departures.len(), 2);
            assert!(entry.departures.iter().all(|d| d.at >= entry.date));
        }
    }
}
