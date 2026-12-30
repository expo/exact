# A text's published first line can be that of an earlier width

**Status** Open · 2026-12-29

**Systems** `engine/core-layout` (`src/modal.rs`, `src/flush.rs`, `LayoutDelta.first_line`)

**Related** LLP 1186

"word 文字", where a fallback font lowers the line with 文字, has its first baseline at 20 px on one line
and at 15 px where 文字 wraps. Resized from 200 to 40 and back to 200 px, the text publishes 15 px. Its
box and the box's own baseline are right.

The published value is the baseline of the host's last answer. When a box takes an earlier width
again, its kept layout is used and the host is not asked. The box's baseline cannot take the value's
place: for a text with clipped overflow it ends at the box's bottom edge, above the line's baseline.

Of the hosts, only the Apple development inspector was found to read the value.
