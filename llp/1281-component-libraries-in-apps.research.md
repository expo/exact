# LLP 1281: What a component library needs from Exact

**Type:** Research
**Status:** Complete
**Systems:** Contract packages, Forma, controls, host presentation and test runners
**Related:** LLP 1218.000 D3, LLP 1172.015, LLP 1172.025, LLP 1241
**Source:** Lightspeed gallery and showcase at `78337ae937993bdcb27f071b09291c4eccfe6247`, Exact at `ec4fdedb2f`

## Which workarounds still earn their place?

A package has one public entry, a design and components that draw one another. A consumer adds Android to the same app it ships on the web and Apple devices. A developer changes an accent, opens a panel and edits the content. Each of these ordinary actions tests a boundary that a single app can avoid.

The library records Exact `393cd50e`. There are 4,014 commits between that pin and this sample. Test an installed copy, without its install hook, so that a substitute slider or a rewritten design cannot hide the result. Use the same Contract files for all builds. A successful check establishes admission. It says nothing about a finger, a keyboard or a screen reader on a device.

## Findings

| Consumer | Observation | Decision to test |
|---|---|---|
| Slider and switch | The install hook chooses a slider for every host from the app's list of targets. A package can select one implementation per build. Android also has a range control. | [1281.000](1281.000-controls-by-target.rfc.md) |
| Collapsible and popover | A caller repeats the open condition around its content. A library's unnamed slot has a placement and a visibility check. Named slots already express a conditional body. | [1281.001](1281.001-content-in-a-disclosure.rfc.md) |
| Checkbox, radio group and table | Safari exposed the three seat choices as toggle buttons. A single choice and three independent toggles have different keyboard behaviour. A mobile table also needs header associations. | [1281.002](1281.002-choice-and-table-semantics.rfc.md) |
| Theme builder | The installer edits the dependency to avoid a preview failure. The compiler now keeps the winning token's origin. Separately, the builder omits destructive text when reporting minimum contrast. | [1281.003](1281.003-app-owned-package-themes.rfc.md) |
| Gallery tests | The package splits menu tests from tests of names, focus, typing and state. Hostless execution and a browser observe different things. | [1281.004](1281.004-testing-a-component-package.rfc.md) |
| Overlays and large collections | Field stacking, long press, platform menus, hover, animation, timers, dynamic options, swipe actions and list windows depend on the host and the owner of the interaction. | [1281.005](1281.005-presenting-transient-content.rfc.md) |

## Confidence

In the published web examples an empty submission showed both errors and moved focus to email. Adding the sample vase raised the packing count from two to three and the total from 130 to 192. Those observations establish that the examples exercise real state. They do not establish release use. The package owns its theme generator, component markup and generated guides. Exact owns the language, development metadata, host behaviour and test observations.

## The earliest refusal

With `host.android` added and the standard slider left in place, all four checks reject the label at `components/slider.contract:10` with `lower-attr-tag`. Its row shows the caption and the current number. The row has `aria-hidden=true` because the range supplies its own name and value. The compiler requires a second, accessible title. All 13 cases in `forms.test.contract` then report unknown before any input. Counting those as 13 runner bugs would lead to the wrong fix.

A separate private package with a design fails `lower-anatomy-slot-placement` on both a conditional and a forwarded unnamed body. Changing to a required named body passed the closed, open and closed observations in a hostless test. This distinguishes a placement rule from a missing rendering operation.

Changing only the slider's outer label to a column in a throwaway copy makes both web and Android checks pass. The input keeps its explicit name. The change loses the label association, so it serves as a control for the experiment. The app's build target alone does not require a different slider.

## Scope of a fix

Exact can qualify the original package against the compiler and the web renderer. The package examples in these designs are separate experiments. They neither gate those fixes nor change what is published by the package. Keep the patched package separate from the baseline. Only a host observation can justify a host change.

## Results

Use the installed gallery with Android added to its host list. Keep the standard package entry. Run the six shared test files and the menu file together, omitting the two cases that depend on a substituted slider. Check the showcase separately. In both apps, use the same files for the shared engine and Chrome.

| Observation | Gallery | Showcase |
|---|---|---|
| Shared engine | 48 of 48 | 12 of 12 |
| Chrome | 45 of 48 | 12 of 12 |

All 111 files of the installed gallery dependency matched their original hashes after the four target checks and tests. All thirteen form cases passed with each target selected in the shared engine. In each of the four compiled plans a separate range kept the name Volume while the displayed number changed from 50 to 75. This tests the data supplied to a host. Device presentation remains unmeasured.

The three remaining browser failures have two causes. Hover opens a tooltip before the first press, so toggling the same flag closes it. The hover card leaves its hover flag set when the second press unpins it. Separately, the colour field ignores an invalid replacement. It keeps the last partial text even as the caller correctly retains the last complete colour. Each failure has an observable result. The browser reports no unknown cases.
