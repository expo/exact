//! The Caltrain Canvas 2D line map drawer and corridor schedule fixture.
//!
//! Runtime schedule queries live in `apps/caltrain/app.rs` over `caltrain-schedule`.
//! This crate keeps the Canvas 2D line map (`map`) behind `export_draw!` and forwards
//! schedule queries to `caltrain-schedule` for repository fixtures that still exercise
//! `DataSource`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod map;

#[allow(unused_imports)]
pub use caltrain_schedule::{distance_m, Station, DAY_START_MS, DEFAULT_LOCATION, STATIONS};
use exact_data_seam::{DataError, DataSource, Value};

/// The Caltrain Canvas 2D drawer and fixture source.
#[derive(Debug, Default)]
pub struct Caltrain;

fn station_value(row: caltrain_schedule::StationRow) -> Value {
    Value::record(vec![
        Value::str(row.id),
        Value::str(row.name),
        Value::Number(f64::from(row.zone)),
        Value::Number(row.distance),
    ])
}

fn departure_value(row: caltrain_schedule::DepartureRow) -> Value {
    Value::record(vec![
        Value::str(&row.id),
        Value::Number(row.train as f64),
        Value::str(row.service),
        Value::str(row.headsign),
        Value::Number(row.at),
    ])
}

fn loc(args: &[Value], i: usize) -> Result<(f64, f64), DataError> {
    match args.get(i) {
        Some(Value::Record(f)) if f.len() == 2 => match (&f[0], &f[1]) {
            (Value::Number(lat), Value::Number(lon)) => {
                caltrain_schedule::check_location(*lat, *lon)
                    .map_err(|msg| DataError::BadArguments(msg.into()))
            }
            _ => Err(DataError::BadArguments("location".into())),
        },
        _ => Err(DataError::BadArguments("location".into())),
    }
}

fn text(args: &[Value], i: usize) -> Result<&str, DataError> {
    args.get(i)
        .and_then(Value::as_str)
        .ok_or_else(|| DataError::BadArguments(format!("argument {i}")))
}

fn arity(args: &[Value], expected: usize) -> Result<(), DataError> {
    if args.len() == expected {
        Ok(())
    } else {
        Err(DataError::BadArguments(format!(
            "expected {expected} arguments, got {}",
            args.len()
        )))
    }
}

fn finite_number(args: &[Value], i: usize) -> Result<f64, DataError> {
    match args.get(i) {
        Some(Value::Number(value)) if value.is_finite() => Ok(*value),
        _ => Err(DataError::BadArguments(format!("argument {i}"))),
    }
}

impl DataSource for Caltrain {
    fn app_id(&self) -> &str {
        "com.exact.caltrain"
    }

    /// The line map is a Canvas 2D surface (LLP 1056).
    fn canvas_surfaces(&self) -> Vec<(String, usize)> {
        vec![("map".into(), 5)]
    }

    fn draw_2d(
        &mut self,
        surface: &str,
        args: &[Value],
        ctx: &exact_data_seam::exact_canvas::Context2d,
        frame: &exact_data_seam::exact_canvas::Frame,
    ) -> Result<bool, exact_data_seam::exact_canvas::DrawError> {
        match surface {
            "map" => map::draw(args, ctx, frame),
            other => Err(format!("no 2D surface `{other}`").into()),
        }
    }

    fn query(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {
        match source {
            "nextTrains" => {
                arity(args, 1)?;
                let entries = caltrain_schedule::next_trains(finite_number(args, 0)?)
                    .map_err(|msg| DataError::BadArguments(msg.into()))?;
                Ok(Value::list(
                    entries
                        .into_iter()
                        .map(|entry| {
                            Value::record(vec![
                                Value::Number(entry.date),
                                Value::record(vec![
                                    Value::str(entry.station),
                                    Value::list(
                                        entry.departures.into_iter().map(departure_value).collect(),
                                    ),
                                ]),
                            ])
                        })
                        .collect(),
                ))
            }
            "defaultLocation" => {
                arity(args, 0)?;
                Ok(Value::record(vec![
                    Value::Number(DEFAULT_LOCATION.0),
                    Value::Number(DEFAULT_LOCATION.1),
                ]))
            }
            "stations" => {
                arity(args, 1)?;
                let location = loc(args, 0)?;
                Ok(Value::list(
                    caltrain_schedule::stations(location)
                        .into_iter()
                        .map(station_value)
                        .collect(),
                ))
            }
            "nearest" => {
                arity(args, 2)?;
                let location = loc(args, 0)?;
                let count = finite_number(args, 1)?;
                let rows = caltrain_schedule::nearest(location, count)
                    .map_err(|msg| DataError::BadArguments(msg.into()))?;
                Ok(Value::list(rows.into_iter().map(station_value).collect()))
            }
            "station" => {
                arity(args, 2)?;
                let id = text(args, 0)?;
                let location = loc(args, 1)?;
                let row = caltrain_schedule::station(id, location)
                    .ok_or_else(|| DataError::Unavailable(format!("station {id}")))?;
                Ok(station_value(row))
            }
            "board" => {
                arity(args, 3)?;
                let id = text(args, 0)?;
                let direction = text(args, 1)?;
                let now_ms = finite_number(args, 2)?;
                let rows =
                    caltrain_schedule::board(id, direction, now_ms).map_err(|err| match err {
                        caltrain_schedule::BoardError::BadArguments(msg) => {
                            DataError::BadArguments(msg.into())
                        }
                        caltrain_schedule::BoardError::UnknownStation(id) => {
                            DataError::Unavailable(format!("station {id}"))
                        }
                    })?;
                Ok(Value::list(rows.into_iter().map(departure_value).collect()))
            }
            "search" => {
                arity(args, 2)?;
                let q = text(args, 0)?;
                let location = loc(args, 1)?;
                Ok(Value::list(
                    caltrain_schedule::search(q, location)
                        .into_iter()
                        .map(station_value)
                        .collect(),
                ))
            }
            other => Err(DataError::UnknownSource(other.into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn location(lat: f64, lon: f64) -> Value {
        Value::record(vec![Value::Number(lat), Value::Number(lon)])
    }

    fn bad(result: Result<Value, DataError>) {
        assert!(matches!(result, Err(DataError::BadArguments(_))));
    }

    #[test]
    fn queries_reject_bad_arity_and_domains() {
        let mut data = Caltrain;
        bad(data.query("defaultLocation", &[Value::Unit]));
        bad(data.query("stations", &[]));
        bad(data.query("stations", &[location(91.0, 0.0)]));
        bad(data.query("stations", &[location(f64::NAN, 0.0)]));
        bad(data.query("stations", &[location(0.0, 181.0)]));
        bad(data.query("nearest", &[location(0.0, 0.0)]));
        for count in [
            Value::str("3"),
            Value::Number(-1.0),
            Value::Number(1.5),
            Value::Number(f64::INFINITY),
            Value::Number(10.0),
        ] {
            bad(data.query("nearest", &[location(0.0, 0.0), count]));
        }
        bad(data.query(
            "station",
            &[Value::str("mv"), location(0.0, 0.0), Value::Unit],
        ));
        bad(data.query("board", &[Value::str("mv"), Value::str("north")]));
        bad(data.query(
            "board",
            &[
                Value::str("mv"),
                Value::str("east"),
                Value::Number(DAY_START_MS),
            ],
        ));
        bad(data.query(
            "board",
            &[
                Value::str("mv"),
                Value::str("north"),
                Value::Number(f64::NAN),
            ],
        ));
        bad(data.query("search", &[Value::str("san"), Value::Unit]));
    }

    #[test]
    fn board_contains_only_not_yet_departed_trains() {
        let mut data = Caltrain;
        let now = DAY_START_MS + 12.0 * 60.0 * 60_000.0;
        let Value::List(board) = data
            .query(
                "board",
                &[Value::str("mv"), Value::str("north"), Value::Number(now)],
            )
            .unwrap()
        else {
            panic!("board must be a list");
        };
        assert!(!board.is_empty());
        assert!(board
            .iter()
            .all(|departure| matches!(departure, Value::Record(fields)
            if matches!(fields.get(4), Some(Value::Number(at)) if *at >= now))));
        let Value::List(after_service) = data
            .query(
                "board",
                &[
                    Value::str("mv"),
                    Value::str("north"),
                    Value::Number(DAY_START_MS + 24.0 * 60.0 * 60_000.0),
                ],
            )
            .unwrap()
        else {
            panic!("board must be a list");
        };
        assert!(after_service.is_empty());
    }
}
