# Softwear

Softwear is Exact’s official e-commerce showcase. Its 46 styles, colors and photos ship with the app. A local Bun server uses SQLite to check availability, price a bag and record a demo order. The store sends no email, takes no payment and ships nothing.

![Softwear’s Eco-Fleece collection in a desktop browser](storefront.png)

## Run the store

[Install Exact from this checkout](../../README.md#install). From the repository root, build the site and start the store in the same terminal.

```sh
cd apps/softwear
mkdir -p ../../target
exact --static-web build . --out ../../target/softwear --json > ../../target/softwear.json
bun server.ts ../../target/softwear
```

Open [localhost:4399](http://localhost:4399/). Keep the build’s JSON file next to the site directory. Exact’s server uses it to check the published files and serve deep links. The site and its API share the origin in [`.env`](.env).

Use fictional details. Anyone with access to this demo can sign in with any email address or open an order by number. The server listens on loopback. Restart it to reset the in-memory stock, accounts and orders. Saved styles and the bag stay in the browser.

## Try a demo order

1. Open [Hoodies](http://localhost:4399/shop?c=hoodies). Sort by price, or open **Filter** to narrow by size and color, then copy the URL to share the selection.
2. Pick the Challenger Eco-Fleece Hoodie. Choose Eco True Navy, or swipe the photos, and the stage takes the color of the garment. Open the photo and press **+**, pinch or double-tap to zoom.
3. Save the style with the heart, select size S and add one to your bag. The plus on any card does the same from a sheet.
4. Apply `FLEECE10`. The $74 hoodie comes to $72.60 with the discount and standard shipping. Standard shipping is free when the discounted subtotal reaches $75.
5. Choose **Check out**, **Use demo details** and **Place order**. Open your account to find the order and saved style, or choose **Buy it again**.

Try size 3XL on the same hoodie to see a sold-out size and a restock request. Try a second browser to see stock change after an order. Colors of the same style and size draw from the same inventory.

## Shop in a terminal

The same store runs in a terminal. Leave the store running, open another terminal at the repository root and run this. The first build takes several minutes.

```sh
cargo run --release --locked -p softwear-terminal
```

The arrow keys choose a style, and its photo appears beside the list if the window has 80 columns or more. Press Enter to open the style, the arrow keys to pick a color and size, and Enter to add it to the bag. The last row of the screen lists the other keys. The bag stays in `~/.local/state/softwear`.

The program `target/release/softwear` has the photos inside, so you can copy it elsewhere. Set `API_BASE_URL` to use a store at another address. Without a store you can still browse and fill the bag.

## How it works

- [`app.contract`](app.contract) declares the routes and API calls. It holds the state and provides it to the screens in [`screens`](screens). [`shell.contract`](shell.contract) puts each screen under the native bar of an app or between the header and footer of the site.
- [`app.forma`](app.forma) defines the colors and icons. [`styles.contract`](styles.contract) defines the type, controls and motion.
- [`native.contract`](native.contract) and [`line.contract`](line.contract) have a file for each platform that draws something its own way: glass, symbol effects and rolling totals on Apple platforms, and swipe to delete there and on Android.
- [`catalog.contract`](catalog.contract) gives [`catalog.json`](catalog.json) a type and defines the search, price and stock calculations. The server reads the same data and recalculates totals before accepting an order.
- On iOS 18 and later and on Android, a product opens from its card, and the photo viewer from the product. The viewer is a `scroll` with [`-exact-max-zoom`](../../docs/site/pages/interactions.md#zoom-a-photo), the platform’s own photo zoom.
- [`terminal.contract`](terminal.contract) draws the terminal version with the catalog, prices, bag rules and colors of the app. [`terminal.ts`](terminal.ts) calls the store and draws the photos as characters, which [`jpeg.ts`](jpeg.ts) reads at an eighth of their size. The program in [`terminal`](terminal) lets that code reach the store and the folder of the bag, and nothing else.
- A native build needs an API origin reachable from the device. Running `bun server.ts` without a site starts just the local API.
- [`server.ts`](server.ts) checks the combined quantity across colors inside the transaction that decrements stock and writes the order. The account page shows the 50 most recent orders.

## Tests

In `apps/softwear`, run the app tests and exercise the server, the published site and the terminal program. The browser and terminal tests use the builds above and start an isolated store on a spare port. The browser tests need Chromium.

```sh
exact test
bun test server.test.ts jpeg.test.ts
EXACT_WEB_DIST=../../target/softwear bun test softwear.test.mjs
SOFTWEAR_TUI=../../target/release/softwear bun test terminal.test.ts
```

For the paginated storefront benchmark with recorded replies, see [Shop](../shop).

## Credits

The site sets headings in Extra and text in Explain Sans, both under the SIL Open Font License in [`assets/fonts`](assets/fonts). The apps use the system font, because the platform draws its bars and menus in it ([`type.contract`](type.contract)). Adapted from the [Softwear template](https://github.com/expo/exact-templates/tree/1294565f08fc4eb0d97982fa488d839a4850ec40/softwear). The retailer listing photos are for this demonstration only. The template’s [photo manifests](https://github.com/expo/exact-templates/tree/1294565f08fc4eb0d97982fa488d839a4850ec40/softwear/app/photos) record their sources. Alternative Apparel is a trademark of its owner. This demo has no affiliation with the brand.
