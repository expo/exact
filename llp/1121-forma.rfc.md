# LLP 1121: Forma: a design system in any language, edited through one API

**Type:** RFC
**Status:** Stub; public text pending

Forma is Exact's design system. An app names its look once, as dials, app axes and tokens whose values are CSS values or expressions over them; the build folds what it can and each host resolves the rest. It also records which host honours which parameter of a native control.

## D8. Button states

A custom button style reads `destructive` from its button through `:destructive:`. For each property, `:disabled:` wins over `:checked:`, which wins over `:destructive:` regardless of source order. A literal role costs no runtime choice. Cancel and Confirm can follow this rule once each has a button attribute.
