# LLP 1153: A website in Exact: nothing native until asked, and what the web still lacks

**Type:** RFC
**Status:** D6 implemented for Contract style rows.

`exact new` for a website writes only what a website needs, with no native host until one is asked for. The document also lists what the web host and Contract's vocabulary lack for sites.

## D6. Custom properties in style rows

Resolve `var(--name)` and `var(--name, fallback)` in the compiler for all hosts.
Follow [CSS inheritance](https://www.w3.org/TR/css-variables-1/) on the expanded
tree, starting at the reader. A slot fill inherits from the element enclosing the
slot. Evaluate each expression in its declaring scope, including references to
other properties. Refuse cycles. Share a computed value among its readers.

Skip a declaration whose value is `none`, then try the next ancestor, the design
token, the fallback and finally an unset row. A declaration on another branch
supplies no value. Name its location when the reader has neither token nor
fallback. Refuse a name absent from the entire app even with a fallback.
Preserve the token-only plan and the web publication of declarations (LLP
1172.011 E6). Compare engine rectangles and colours with CSS in Chromium
before and after removing the inner declaration.
