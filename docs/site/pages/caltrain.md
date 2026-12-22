# Caltrain

Caltrain shows train departures, a station picker with search, nearby stations
and a line map. It has no JavaScript: Contract draws the app, and a Rust crate
supplies its data. Around the app are a widget, a watch screen and two Live
Activities that use the same schedule.

The schedule is invented and built in, so the app needs no server.

## What the app shows

| Route | What it shows |
| --- | --- |
| `/` | The next trains in each direction, with countdowns, and the line map |
| `/stations` | Every station, with search and the distance to each |
| `/web-deck` | An HTML page from `deck/` in an `iframe` |

## Run the example

Caltrain's Rust crates use others in the checkout, so run it there. You need
Rust's `cargo`. From `apps/caltrain`, open the app in a session:

```sh
exact open /
exact show
```

The first `exact open` compiles the data crate, which can take a minute. `exact
show` then prints the screen, from the station's name to each train's time.

Change the station as a person would, then read the screen again:

```sh
exact press change-station
exact type station-search Palo
exact press station-paloalto
exact show station-name
exact close
```

The last screen is for Palo Alto.

## Run the tests

`app.test.contract` holds the app's own tests, which use the same steps:

```contract
test "changing the station goes through the stations screen":
  tap "change-station"
  clock settle
  expect tree has "stations-screen"
  type "station-search" "Palo"
  expect tree has "station-paloalto"
  tap "station-paloalto"
  clock settle
  expect text "station-name" == "Palo Alto"
```

Run them from `apps/caltrain`, and the Rust tests from the root of the checkout:

```sh
exact test
cargo test -p caltrain -p caltrain-data
```

See [testing](testing.md) for more steps and expectations.

## How it fits together

| File | What it holds |
| --- | --- |
| `app.contract` | The views, the routes and the actions |
| `data/` | The Rust crate that answers each `resource`, and draws the map |
| `logic/` | A small crate that exports the data crate as the app's module |
| `widget.contract` | The Next Trains widget, for the Home Screen and the Lock Screen |
| `activities.contract` | The departure and service alert Live Activities |
| `watch.contract` | The Apple Watch screen |
| `app.json` | The manifest that names all of them |

In Contract, a `resource` calls a function of the data crate by name and states
the type of the answer:

```contract
resource station = station(selectedId, location) as shape Station
resource northBoard = board(selectedId, "north", nowMs) as shape Departure[]
```

When `selectedId` or `nowMs` changes, the resource asks again. In `data/`, one
`query` function receives the name and the arguments. The widget and the watch
ask the same crate, so all of them agree on the next train.

The [app.json reference](../../@main/contract/reference/APP-JSON.md#system-integration)
describes the `widgets`, `live_activities` and `watch` entries.

## Check a platform

`exact check android` accepts the app. The other platforms each refuse a part of
it, which shows what to change when you copy the code:

| Command | What it refuses |
| --- | --- |
| `exact check ios` | The `iframe`, and the `region` role on three elements |
| `exact check macos` | The `iframe`, until it has a `sandbox` attribute |
| `exact check linux` | The service alert, until `app.json` names the public HTTPS address that sends its updates |
| `exact check web` | The station data, because a static site needs [Rust resources](../../@main/web/REFERENCE.md#refusals) with arguments that are known when it is built |
