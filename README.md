# Which row came back?

I opened Product from Home in the [history fixture](https://github.com/expo/exact/blob/2acfa46ff8675579feada24a44f984f9fd44e570/web/tests/routes/history.contract#L115-L118) and scrolled until 18 was the first full row. I visited Search, selected Home, used browser Back to return to Search, then used Forward to open Product again.

These are the numbers I saw in Chromium on Linux. Click a crop to see the whole window.

| Build | Before leaving Product | After Forward |
| --- | --- | --- |
| Review | [![First full row 18](screens/row-18.png)](screens/product-d3cf877d.png) | [![First full row 18](screens/row-18.png)](screens/product-d3cf877d.png) |
| Review with the mount check removed | [![First full row 18](screens/row-18.png)](screens/product-d3cf877d.png) | [![First full row 0](screens/row-0.png)](screens/returned-c0f26bc7.png) |

On the [review](https://github.com/expo/exact/commit/2acfa46ff8675579feada24a44f984f9fd44e570) and its [base](https://github.com/expo/exact/commit/8ccf1991b92e20cddd071fadd43307c5e7085c39), the same list stayed at 550 px and showed rows 18–20 after both returns. Its pixels matched the original list in all four runs across the two builds in development and release.

In the fifth run I made [the renderer](https://github.com/expo/exact/blob/2acfa46ff8675579feada24a44f984f9fd44e570/web/src/route-retained-scroll.js#L4) rely on DOM attributes alone when a scrollable row mounts. It lost the list’s place. The same node came back at 0 px with rows 0–3 visible.

[Every step and full screen](trips.md) shows the path, visible rows, measured offset, node identity check and any writes to the list’s scroll offset. [SHA256SUMS](SHA256SUMS) covers the results and images. All five runs used Chromium 139.0.7258.5 at 730 × 780.

To repeat the gesture, use [the browser test from the review](https://github.com/expo/exact/blob/2acfa46ff8675579feada24a44f984f9fd44e570/web/tests/routes/history.mjs#L394-L406). After installing the checkout’s test dependencies, run this at its root.

    bun test web/tests/routes/browser.test.mjs --test-name-pattern 'routed history mounted-list-after-push'

The screenshots and the terminal test use the same fixture. For the pictures I clicked through it with Playwright and checked the numbers against the list’s text rectangles.
