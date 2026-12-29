# On Linux a soft hyphen can wrap a text in a box of its own width

**Status** Open · 2026-12-29

**Systems** Linux host (`host/linux/src/shaped.rs`, `layout`)

**Related** LLP 1186

"при&shy;i" (Cyrillic letters, a soft hyphen, a Latin letter) in 16 px Sans is 34 px wide and 19 px
high when it is measured without a width. At widths from 34 to 35.75 px Pango still breaks it at the
soft hyphen, and it is 38 px high. A box as wide as its content is then one line high, while its text
takes two.

Pango does this where the script changes at the soft hyphen and the letters behind it are narrower
than a hyphen.

This comes from Pango 1.52.1, run alone. No app was driven.
