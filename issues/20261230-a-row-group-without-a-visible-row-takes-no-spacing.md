# A row group without a visible row takes no spacing from its table's height

**Status** Open · 2026-12-30

**Systems** Layout (`engine/core-layout/src/table.rs`, `layout/grid/src/table_rows.rs`)

**Related** LLP 1186.000 S12.3

If a `thead`, `tbody` or `tfoot` has no rows, or only rows with `display: none`, and the table has a
`height` or `min-height` that its rows do not fill, both browsers compared make the visible rows lower by
one `border-spacing` for each such group. In Exact the group takes no space.

An app can write it: a `tbody` whose `for` has no items yet.

A table with 2px of spacing, one row with a box 10px high, and one such group after it:

| | Chromium | Firefox | Exact |
|---|---|---|---|
| `height: 80px`: height of the visible row | 74 | 74 | 76 |
| The same with two such groups | 72 | 72 | 76 |
| `height: 80px`: place and height of the group | y 76, 0 | y 78, 0 | y 0, 0 |
| No height: height of the table | 16 | 18 | 16 |

The browsers agree only about the height of the visible rows. Firefox counts the spacing of the group in
every table and puts it before the group. Chromium takes it only from a height that is shared out, and
leaves it empty at the end of the table: with `height: 80px` the group ends at 76, so 4px are left below
it instead of 2. Without a table height Exact does as Chromium does.

They also differ where no row is visible at all: with `height: 80px`, Chromium makes the one group 76px
high and Firefox 0. Exact gives it 0.

The solver gets no item for such a group, so it does not know that there is one. A cure would tell it how
many there are, and take their spacing from the height that it shares out.
