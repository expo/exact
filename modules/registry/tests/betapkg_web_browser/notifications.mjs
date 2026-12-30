// Web push and the number on an installed app's icon, in published apps and their worker.
import { expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { runInNewContext } from "node:vm";
import { tool } from "../../../../tools/browser/paths.mjs";
import { suiteBrowser } from "../../../../tools/browser/launch.mjs";
import { staticPublication } from "../../../../web/serve/static-publication.mjs";
import { withStaticHandler } from "../../../../web/tests/route-loading/publication-host.mjs";
import { scriptIn } from "../../../../web/tests/support/browser.mjs";

const ROOT = resolve(import.meta.dir, "../../../..");

test("web push clicks open only destinations under the publication root", async () => {
  const root = "https://example.org/app/";
  const opened = [], events = [];
  let shown;
  const self = {
    location: new URL("exact-pkg/notifications/push-worker.js", root),
    registration: {async showNotification(title, options) { shown = {title, ...options, close() {}}; }},
    clients: {matchAll: async () => [], openWindow: async url => opened.push(url)},
    addEventListener(name, fn) { this[name] = fn; },
  };
  const source = readFileSync(join(ROOT, "modules/packages/notifications/web/push-worker.js"), "utf8");
  class Channel {
    postMessage({kind, navigate}) { events.push([kind, navigate]); }
    close() {}
  }
  runInNewContext(source, {self, URL, BroadcastChannel: Channel});
  let done;
  const waitUntil = job => { done = job; };
  for (const navigate of [undefined, "", "https://other.example/", "../outside", "notes/3"]) {
    self.push({data: {json: () => ({notification: {title: "Review", navigate}})}, waitUntil});
    await done;
    self.notificationclick({notification: shown, waitUntil});
    await done;
    const target = navigate === "notes/3" ? root + navigate : "";
    expect(events.splice(0)).toEqual([["push", target], ["notificationclick", target]]);
  }
  expect(opened).toEqual([root, root, root, root, root + "notes/3"]);
  shown.data.navigate = "../outside";
  self.notificationclick({notification: shown, waitUntil});
  await done;
  expect(opened.at(-1)).toBe(root);
});

test("web push policy allows the published worker on a live Markdown page", async () => {
  const exact = tool(ROOT, "exact", ["-p", "exact-cli", "--bin", "exact"]);
  const alerts = join(ROOT, "modules/packages/notifications/tests/alerts");
  const app = mkdtempSync(join(tmpdir(), "exact-alerts-reader-"));
  const site = join(app, "site");
  try {
    const manifest = JSON.parse(readFileSync(join(alerts, "app.json")));
    const source = readFileSync(join(alerts, "app.contract"), "utf8");
    writeFileSync(join(app, "app.json"), JSON.stringify({...manifest, web_live_markdown: true}));
    writeFileSync(join(app, "app.contract"), source + '      text alert.body markup="markdown"\n');
    const build = Bun.spawnSync([exact, "--static-web", "build", app, "--out", site, "--json"]);
    expect(build.exitCode, build.stdout.toString()).toBe(0);
    writeFileSync(site + ".json", build.stdout);
    const {found} = await staticPublication(site)("/");
    expect(found.policy).toContain("; worker-src 'self';");
    const record = JSON.parse(build.stdout);
    record.result.reader_policies["index.html"] = found.policy.replace("worker-src 'self'", "worker-src 'none'");
    writeFileSync(site + ".json", JSON.stringify(record));
    expect(() => staticPublication(site)).toThrow("Invalid recorded policy");
  } finally {
    rmSync(app, {recursive: true, force: true});
  }
}, 60_000);

test("the web refuses a badge count that other hosts refuse", async () => {
  const {implementation} = await import("../../../packages/notifications/web/badge.mjs");
  for (const count of [1.5, -1, 2 ** 31, undefined]) {
    await expect(implementation().setAppBadge({count})).rejects.toThrow("invalidArgument");
  }
});

test("the icon of an installed web app shows and clears its number", async () => {
  const exact = tool(ROOT, "exact", ["-p", "exact-cli", "--bin", "exact"]);
  const app = join(ROOT, "modules/packages/notifications/tests/badge");
  const dir = mkdtempSync(join(tmpdir(), "exact-badge-"));
  const site = join(dir, "site");
  const browser = await suiteBrowser();
  try {
    const build = Bun.spawnSync([exact, "--static-web", "build", app, "--out", site, "--json"]);
    expect(build.exitCode, build.stdout.toString()).toBe(0);
    writeFileSync(site + ".json", build.stdout);
    await withStaticHandler(site, async origin => {
      const open = async setup => {
        const page = await browser.newPage();
        await page.addInitScript(() => {
          window.badges = [];
          for (const name of ["setAppBadge", "clearAppBadge"]) {
            const own = Navigator.prototype[name];
            Navigator.prototype[name] = function (...args) {
              window.badges.push([name, ...args]);
              return own.apply(this, args);
            };
          }
        });
        if (setup) await page.addInitScript(setup);
        await page.goto(origin);
        return page;
      };
      const page = await open();
      await page.getByText("Three", {exact: true}).click();
      await page.getByText("Clear", {exact: true}).click();
      await page.getByText("Twelve", {exact: true}).click();
      await page.getByText("Shown 12").waitFor();
      expect(await page.evaluate(() => window.badges)).toEqual([["setAppBadge", 3], ["clearAppBadge"], ["setAppBadge", 12]]);
      const refused = await open(() => {
        Navigator.prototype.setAppBadge = async () => { throw new DOMException("Off", "NotAllowedError"); };
      });
      await refused.getByText("Twelve", {exact: true}).click();
      await refused.getByText("PermissionDenied").waitFor();
      const missing = await open(() => { delete Navigator.prototype.setAppBadge; });
      const logged = [];
      missing.on("console", message => logged.push(message.text()));
      await missing.getByText("Three", {exact: true}).click();
      await missing.getByText("Twelve", {exact: true}).click();
      await missing.getByText("Unavailable").waitFor();
      expect(logged).toEqual([]);
    });
  } finally {
    await browser.close();
    rmSync(dir, {recursive: true, force: true});
  }
}, 60_000);

test("published web push registers on demand and forwards receipt and click", async () => {
  const exact = tool(ROOT, "exact", ["-p", "exact-cli", "--bin", "exact"]);
  const app = join(ROOT, "modules/packages/notifications/tests/alerts");
  const dir = mkdtempSync(join(tmpdir(), "exact-alerts-"));
  const site = join(dir, "site");
  const browser = await suiteBrowser();
  try {
    const build = Bun.spawnSync([exact, "--static-web", "build", app, "--out", site, "--json"]);
    expect(build.exitCode, build.stdout.toString()).toBe(0);
    writeFileSync(site + ".json", build.stdout);
    await withStaticHandler(site, async origin => {
      const page = await browser.newPage({permissions: ["notifications"]});
      const cdp = await page.context().newCDPSession(page);
      const registered = new Promise(resolve => cdp.on("ServiceWorker.workerRegistrationUpdated", event => {
        if (event.registrations.length) resolve(event.registrations[0].registrationId);
      }));
      await cdp.send("ServiceWorker.enable");
      await page.addInitScript(() => {
        // Some engines expose ReadableStream without its async iterator.
        delete ReadableStream.prototype[Symbol.asyncIterator];
        Object.defineProperty(Notification, "permission", {get: () => window.permission ?? "default"});
        Notification.requestPermission = async () => {
          window.prompted = navigator.userActivation.isActive;
          return "denied";
        };
        const sub = {
          endpoint: "https://push.example/alerts", keys: {auth: "auth", p256dh: "key"},
          async unsubscribe() { window.calls.push("off"); return true; },
        };
        window.calls = [];
        PushManager.prototype.subscribe = async function (options) {
          window.calls.push("on");
          window.subscriptionOptions = options;
          return sub;
        };
        PushManager.prototype.getSubscription = async () => sub;
      });
      await page.goto(origin);
      const enable = page.getByText("Enable alerts");
      await enable.click();
      await page.getByText("Failed").waitFor();
      expect(await page.evaluate(async () =>
        [window.prompted, (await navigator.serviceWorker.getRegistrations()).length])).toEqual([true, 0]);
      await page.evaluate(() => { window.permission = "granted"; });
      const activated = page.context().waitForEvent("serviceworker");
      await enable.click();
      const worker = await activated;
      await page.getByText("Token received").waitFor();
      const key = JSON.parse(readFileSync(join(app, "app.json"))).config["@exact/notifications"]["web.vapidPublicKey"];
      expect(await page.evaluate(() => window.subscriptionOptions)).toEqual({userVisibleOnly: true, applicationServerKey: key});

      await worker.evaluate(() => {
        // The headless shell denies system notifications even with the grant.
        if (Notification.permission !== "granted") {
          self.registration.showNotification = async (title, options) => { self.shown = {title, ...options}; };
        }
      });
      const notification = {title: "Review", body: "Chapter 3", tag: "note", data: {id: 3}, navigate: origin};
      await cdp.send("ServiceWorker.deliverPushMessage", {
        origin: new URL(origin).origin, registrationId: await registered,
        data: JSON.stringify({web_push: 8030, notification}),
      });
      await page.getByText("push Review", {exact: true}).waitFor();
      const shown = await worker.evaluate(async () => {
        const note = self.shown ?? (await self.registration.getNotifications())[0];
        // A synthetic click has no user activation to focus a window.
        WindowClient.prototype.focus = async function () { self.focused = this.url; };
        let done;
        const click = Object.assign(new Event("notificationclick"), {
          notification: self.shown ? {...note, close() {}} : note,
          waitUntil(job) { done = job; },
        });
        self.dispatchEvent(click);
        await done;
        return {title: note.title, body: note.body, tag: note.tag, data: note.data.data, navigate: self.focused};
      });
      expect(shown).toEqual(notification);
      await page.getByText("notificationclick Review", {exact: true}).waitFor();
      const runtime = readFileSync(scriptIn(site, "exact-modules.*.mjs"), "utf8");
      expect(runtime).not.toContain('"types":{"PushEvent"');
      await page.getByText("Stop alerts").click();
      await page.waitForFunction(() => window.calls.join() === "on,off");
      // Push stays off when the person turns it off while the browser still asks.
      await page.evaluate(() => {
        window.permission = "default";
        window.calls = [];
        Notification.requestPermission = () => new Promise(resolve => { window.answer = resolve; });
      });
      await enable.click();
      await page.waitForFunction(() => window.answer);
      await page.getByText("Stop alerts").click();
      await page.evaluate(async () => {
        // A call that did not wait for its turn would be done after its own look at the workers.
        await navigator.serviceWorker.getRegistrations();
        window.permission = "granted";
        window.answer("granted");
      });
      await page.waitForFunction(() => window.calls.length === 2);
      expect(await page.evaluate(() => window.calls)).toEqual(["on", "off"]);
      const push = scriptIn(site, "exact-pkg/notifications/*/push.mjs").slice(site.length);
      expect(await page.evaluate(async ([key, push]) => {
        const {implementation} = await import(push);
        const adapter = implementation({config: {"web.vapidPublicKey": key}});
        const token = JSON.parse((await adapter.subscribePush()).token);
        // One call is cancelled while the browser asks, the other while it waits for its turn.
        window.permission = "default";
        window.calls = [];
        Object.defineProperty(navigator, "userActivation", {value: {isActive: true}});
        let prompts = 0;
        const calls = new AbortController(), asked = new Promise(started => {
          Notification.requestPermission = () => prompts++ ? "default" : new Promise(started);
        });
        const cancelled = [0, 1].map(() => adapter.subscribePush({}, calls.signal).catch(error => error.code));
        const answer = await asked;
        calls.abort();
        // The person dismisses the question. Nothing may ask it again.
        answer("default");
        const ended = [...await Promise.all(cancelled), prompts, window.calls.length];
        window.permission = "denied";
        const refused = await adapter.subscribePush().catch(error => error.code);
        window.permission = "granted";
        const workers = navigator.serviceWorker;
        const [own] = await workers.getRegistrations();
        workers.getRegistrations = async () => [
          {scope: own.scope, installing: {scriptURL: new URL("other.js", own.scope).href}},
        ];
        const occupied = await adapter.subscribePush().catch(error => error.code);
        delete workers.getRegistrations;
        window.PushManager = undefined;
        const unavailable = await adapter.subscribePush().catch(error => error.code);
        const read = adapter.pushEvents({signal: new AbortController().signal}).next();
        adapter.destroy();
        const sender = new BroadcastChannel(own.active.scriptURL);
        sender.postMessage("after destroy");
        sender.close();
        return {token, ended, refused, occupied, unavailable, done: (await read).done};
      }, [key, push])).toEqual({
        token: {endpoint: "https://push.example/alerts", keys: {auth: "auth", p256dh: "key"}},
        ended: ["Cancelled", "Cancelled", 1, 0],
        refused: "PermissionDenied", occupied: "Unavailable", unavailable: "Unavailable", done: true,
      });
      await page.close();
    });
  } finally {
    await browser.close();
    rmSync(dir, {recursive: true, force: true});
  }
}, 30000);
