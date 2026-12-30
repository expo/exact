//! Caltrain compiled app code (`LLP 1279`).
//!
//! Answers the corridor schedule queries for the phone, watch, widget, macOS,
//! Android, Linux, and web builds from one typed `App`.

#![deny(warnings)]

#[path = "schedule/src/lib.rs"]
#[allow(dead_code)]
mod schedule;

use exact_app::{Error, Table};
use exact_types::{
    Departure, Location, NextTrainsEntry, NextTrainsProps, Station, WidgetDeparture,
};

exact_app::export!(App: defaultLocation, stations, nearest, station, board, search, nextTrains);

#[derive(Default)]
struct App;

fn station_row(row: schedule::StationRow) -> Station {
    Station {
        id: row.id.into(),
        name: row.name.into(),
        zone: f64::from(row.zone),
        distance: row.distance,
    }
}

fn check_location(location: Location) -> Result<(f64, f64), Error> {
    schedule::check_location(location.lat, location.lon)
        .map_err(|msg| Error::code("E_BAD_ARGUMENTS", msg))
}

impl App {
    async fn default_location(&self) -> Result<Location, Error> {
        Ok(Location {
            lat: schedule::DEFAULT_LOCATION.0,
            lon: schedule::DEFAULT_LOCATION.1,
        })
    }

    async fn stations(&self, location: Location) -> Result<Table<Station>, Error> {
        let loc = check_location(location)?;
        Ok(schedule::stations(loc)
            .into_iter()
            .map(station_row)
            .collect())
    }

    async fn nearest(&self, location: Location, count: f64) -> Result<Table<Station>, Error> {
        let loc = check_location(location)?;
        let rows =
            schedule::nearest(loc, count).map_err(|msg| Error::code("E_BAD_ARGUMENTS", msg))?;
        Ok(rows.into_iter().map(station_row).collect())
    }

    async fn station(&self, id: String, location: Location) -> Result<Station, Error> {
        let loc = check_location(location)?;
        let row = schedule::station(&id, loc)
            .ok_or_else(|| Error::code("E_UNAVAILABLE", format!("station {id}")))?;
        Ok(station_row(row))
    }

    async fn board(
        &self,
        id: String,
        direction: String,
        now_ms: f64,
    ) -> Result<Table<Departure>, Error> {
        let rows = schedule::board(&id, &direction, now_ms).map_err(|err| match err {
            schedule::BoardError::BadArguments(msg) => Error::code("E_BAD_ARGUMENTS", msg),
            schedule::BoardError::UnknownStation(id) => {
                Error::code("E_UNAVAILABLE", format!("station {id}"))
            }
        })?;
        Ok(rows
            .into_iter()
            .map(|row| Departure {
                id: row.id,
                train: row.train as f64,
                service: row.service.into(),
                headsign: row.headsign.into(),
                at: row.at,
            })
            .collect())
    }

    async fn search(&self, query: String, location: Location) -> Result<Table<Station>, Error> {
        let loc = check_location(location)?;
        Ok(schedule::search(&query, loc)
            .into_iter()
            .map(station_row)
            .collect())
    }

    async fn next_trains(&self, now_ms: f64) -> Result<Vec<NextTrainsEntry>, Error> {
        let entries =
            schedule::next_trains(now_ms).map_err(|msg| Error::code("E_BAD_ARGUMENTS", msg))?;
        Ok(entries
            .into_iter()
            .map(|entry| NextTrainsEntry {
                date: entry.date,
                props: NextTrainsProps {
                    station: entry.station.into(),
                    departures: entry
                        .departures
                        .into_iter()
                        .map(|d| WidgetDeparture {
                            id: d.id,
                            train: d.train as f64,
                            service: d.service.into(),
                            headsign: d.headsign.into(),
                            at: d.at,
                        })
                        .collect(),
                },
            })
            .collect())
    }
}
