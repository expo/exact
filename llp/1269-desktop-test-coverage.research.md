# LLP 1269: Desktop tests stopped before input

**Type:** Research
**Status:** Draft
**Systems:** Authored Contract tests, engine development sessions
**Related:** LLP 1191, LLP 1248, LLP 1258.003, LLP 1269.000

## What runs

A desktop mail app passes `exact check macos app.contract --json`. In
three authored suites, 6 root, 21 composer and 17 conversation cases
each have zero inputs, zero carrier requests and no checkpoint. All
44 stop before execution. Of these, 21 fail plan admission (6, 7 and
8 respectively). The other 23 require a presenter by declaration, 21
for macOS and 2 for Linux. A hostless run cannot satisfy them.

## Why

The test engine tries portable styles and then a mobile native table.
The desktop plan uses text selection (9 sites), propagation stops (15),
pointer down (2), caret color (23), resize (4), two-argument waits (6)
and outline style values (37). The AppKit host has its own admission
rules. Removing these uses just for tests changes the program.

## Measurement

Classify every case at its first barrier. Count plan admission, session
startup, first input or successful assertion, and terminal verdict
separately. Count a reachable failing assertion as evidence about
coverage only. Keep synthetic controls for a wrong expected value and
a capability outside the selected table. A hostless runner cannot
establish physical selection, timing, focus rings or pixel output.

## Results

All 21 eligible cases passed plan admission in explicit desktop mode.
Each produced a checkpoint with an open, eight deliveries and a clock
step. All stopped at the first key step. One case also caught a false
readiness value. Zero of the original 44 cases passed.

The data replies exposed a separate limitation. A symlink and its
canonical checkout can produce duplicate path dependencies in the
generated carrier. With canonical paths the builder still constructs
a unit struct. A store with fields needs an instance, an isolated
storage directory, activation and asynchronous answers. Calling only
its synchronous query would read placeholders. Constructor support
alone would leave the test misleading.

A separate offline case on the same app injected ten unavailable
replies, with zero actual carrier requests. It verified the account
scope, typed a query into the search field, read it from state and
the field, cleared it and checked the scope again. A wrong label
failed at the assertion. A press requesting native text selection
failed even with a following assertion true at startup.

For the original suites the next experiment should run a host-qualified
keyboard action against the real data module, observe its state change,
and check the same route with a wrong expectation. Keep platform
qualification distinct from the deterministic offline action test.
