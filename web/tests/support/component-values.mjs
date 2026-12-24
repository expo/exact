import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { decodePng, encodePng } from '../../../tools/browser/png.mjs';

export async function componentPercent(publish, visit) {
  const html = publish('component-percent', `fn pct(n: number) -> string = \`\${round(n)}%\`
component App:
  state n = 25
  action grow:
    n = 100 - n
  view:
    column padding-left=min(n, 50) margin-left=(n > 25 ? -n : 0) testId="holder":
      Bar(value=n)
      Bar(value=50)
      row display="grid" grid-template-columns=\`[first] minmax(0, \${n}px) 1fr\`
        backgroundMaterial=(n == 25 ? "sidebar" : "glass") background-color="#123456"
        width=\`min(max(\${n}px, 16px), calc(100vw - 20px))\`
        column-gap=(n / 25)
        testId="tracks"
        box width=4 height=4 rotate=(n * 2) order=(-n) border-radius=(n / 25)
          border-width="-exact-hairline"
          border-style="solid"
          testId="mark"
        box width=\`calc(150% / \${n})\` testId="part" backgroundMaterial="regular"
      button "Grow" press=grow
component Bar:
  props:
    value: number
  view:
    column width=200:
      column width=pct(value) height=10 opacity=(value / 100) background-color="red" testId="bar"
`, false);
  await visit(html, async (page, url) => {
    await page.goto(url.href);
    const widths = () => page.getByTestId('bar').evaluateAll(nodes => nodes.map(n => n.getBoundingClientRect().width));
    expect(await widths()).toEqual([50, 100]);
    const paint = id => page.getByTestId(id).evaluate(el => {
      const style = getComputedStyle(el);
      return [style.backgroundColor, style.backdropFilter];
    });
    const tint = 'rgb(18, 52, 86)', blur = 'blur(20px) saturate(1.5)', sidebar = 'blur(30px) saturate(1.8)';
    expect(await paint('tracks')).toEqual([tint, sidebar]);
    expect(await paint('part')).toEqual(['rgba(255, 255, 255, 0.3)', 'blur(30px) saturate(1)']);
    await page.getByRole('button', {name: 'Grow'}).click();
    expect(await widths()).toEqual([150, 100]);
    expect(await paint('tracks')).toEqual([tint, blur]);
    expect(await page.getByTestId('holder').evaluate(el => [el.style.paddingLeft, el.style.marginLeft]))
      .toEqual(['50px', '-75px']);
    expect(await page.getByTestId('tracks').evaluate(el => [el.offsetWidth, el.style.columnGap, el.style.gridTemplateColumns]))
      .toEqual([75, '3px', '[first] minmax(0px, 75px) 1fr']);
    expect(await page.getByTestId('mark').evaluate(el => [el.style.rotate, el.style.order, el.style.borderTopLeftRadius, getComputedStyle(el).borderTopWidth]))
      .toEqual(['150deg', '-75', '3px', '1px']);
    expect(await page.getByTestId('part').evaluate(el => el.style.width)).toBe('2%');
    expect(await page.getByTestId('bar').evaluateAll(nodes => nodes.map(n => n.style.opacity))).toEqual(['0.75', '0.5']);
    await page.getByRole('button', {name: 'Grow'}).click();
    expect(await paint('tracks')).toEqual([tint, sidebar]);
    const media = await page.context().newCDPSession(page);
    await media.send('Emulation.setEmulatedMedia', {features: [{name: 'prefers-reduced-transparency', value: 'reduce'}]});
    expect(await paint('part')).toEqual([expect.stringMatching(/^rgb\(/), 'none']);
    expect(await paint('tracks')).toEqual([tint, 'none']);
  });
}

export async function imageAlternatives(publish, visit) {
  const html = publish('image-alternatives', `component App:
  state label = "Sunrise"
  action change:
    label = (label == "" ? "Sunset" : "")
  view:
    main:
      image "/sky.svg" alt=label
      image "symbol:star" alt=label
      image (label == "" ? "symbol:add" : "symbol:star") alt=label
      button "Change" press=change
`, false);
  await visit(html, async (page, url) => {
    await page.goto(url.href);
    const change = page.getByRole('button', {name: 'Change'});
    const images = page.getByRole('img');
    expect(await page.getByRole('img', {name: 'Sunrise'}).count()).toBe(3);
    await change.click();
    expect(await images.count()).toBe(0);
    expect(await page.locator('img').getAttribute('alt')).toBe('');
    expect(await page.locator('svg[aria-hidden=true]').count()).toBe(2);
    await change.click();
    expect(await page.getByRole('img', {name: 'Sunset'}).count()).toBe(3);
    expect(await page.locator('img').getAttribute('alt')).toBe('Sunset');
  }, path => {
    if (path === '/sky.svg') {
      return new Response('<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"/>',
        {headers: {'content-type': 'image/svg+xml'}});
    }
  });
}

export function symbolTests(publish, visit) {
  test('symbols follow the current widget role', () => symbolRoles(publish, visit));

  test('a focusable symbol stays exposed', async () => {
    const html = publish('symbol-focus', `component App:
  view:
    row role="button" tabindex=0 aria-label="Add":
      image "symbol:add" alt="Add" tabindex=0
      image "symbol:more" alt="More" tabindex=-1
`, false);
    await visit(html, async (page, url) => {
      await page.goto(url.href);
      await page.keyboard.press('Tab');
      await page.keyboard.press('Tab');
      const images = page.locator('svg');
      expect(await images.first().evaluate(node => node === document.activeElement)).toBe(true);
      await images.last().focus();
      expect(await images.last().evaluate(node => node === document.activeElement)).toBe(true);
      expect(await page.locator('svg[aria-hidden=true]').count()).toBe(0);
      expect(await page.getByRole('img').count()).toBe(2);
    });
  });

  for (const tag of ['button', 'link']) test(`symbols after nested ${tag} elements stay exposed`, async () => {
    const control = tag === 'link' ? 'link href="https://example.com/"' : tag;
    const html = publish('symbol-' + tag, `component App:
  view:
    ${control} aria-label="Outer":
      row role="${tag === 'link' ? 'group' : 'button'}" aria-label="Wrapper":
        ${control} aria-label="Inner":
          image "symbol:add"
        image "symbol:more" alt="More"
      image "symbol:add" alt="Add"
`, false);
    await visit(html, async (page, url) => {
      await page.goto(url.href);
      const images = page.locator('svg');
      expect(await images.first().getAttribute('aria-hidden')).toBe('true');
      const standalone = await images.evaluateAll(nodes => nodes.slice(1).map(node =>
        !node.closest('button,a,[role=button]') && !node.hasAttribute('aria-hidden')));
      expect(standalone).toEqual([true, true]);
    });
  });
}

async function symbolRoles(publish, visit) {
  const html = publish('symbol-roles', `component App:
  state on = false
  action toggle:
    on = !on
  view:
    column:
      button "Toggle" press=toggle
      if on:
        text "Changed"
      for item in ["One", "Two"] key=item:
        row role=(on ? "button" : "group") aria-label=item:
          image "symbol:add" alt=(on ? "" : item)
      row role=(on ? "link" : "button") aria-label="Add" tabindex=0:
        image "symbol:add"
`, false);
  await visit(html, async (page, url) => {
    await page.goto(url.href);
    const hidden = () => page.locator('svg').evaluateAll(nodes =>
      nodes.map(node => node.getAttribute('aria-hidden') === 'true'));
    const toggle = page.getByRole('button', {name: 'Toggle'});
    expect(await hidden()).toEqual([false, false, true]);
    await toggle.click();
    expect(await page.getByRole('link', {name: 'Add'}).count()).toBe(1);
    expect(await hidden()).toEqual([true, true, true]);
    await toggle.click();
    expect(await hidden()).toEqual([false, false, true]);
    expect(await page.getByRole('img').count()).toBe(2);
    for (const name of ['One', 'Two']) {
      expect(await page.getByRole('img', {name}).count()).toBe(1);
    }
  });
}

export async function functionIcons(build, visit) {
  const {result, out} = build('function-icons', `fn choose(n: number) -> string = n == 25 ? "symbol:icon.sunrise" : "symbol:icon.moon"
type Viewport = { width: number, prefersReducedMotion: bool }
component App:
  resource viewport = exactViewport() as shape Viewport
  state n = 25
  state tint = "#123456"
  state name = "moon"
  action reject:
    name = "missing"
  action edit(value: string):
    tint = value
  action grow:
    n = 75
  view:
    column width=viewport.width:
      image (n == 25 ? "symbol:icon.mark" : "symbol:icon.moon") width=24 height=24 color=tint alt="Mark"
      image choose(n) alt="Sky" width=100 height=30 color=tint testId="bar"
      image (n == 25 ? "/preview.png" : "symbol:icon." + name) alt="Preview" testId="preview"
      image ("symbol:" + (n == 25 ? "close" : "xmark")) alt="Close" testId="alias"
      button "Unknown icon" press=reject
      input aria-label="Tint" value=tint input=edit
      text \`\${n}\` translate=(n == 25 ? "-50%" : "2px -50%") testId="label"
      button press=grow:
        text "Grow"
        image (n == 25 ? "/preview.png" : choose(n)) alt=""
      row role=(n == 25 ? "group" : "button") aria-label="Change":
        image choose(n) alt=(n == 25 ? "Sunrise" : "")
      if n == 75:
        button aria-label="Add" press=grow:
          image "symbol:add"
`, false, {
  "app.forma": `forma chart
icons
  icon.mark = icon(svg "icons/mark.svg")
  icon.sunrise = icon(sf "sunrise.fill", svg "icons/sun-horizon.svg")
  icon.moon = icon(sf "moon.stars.fill", svg "icons/moon.svg")
`,
  "assets/icons/mark.svg": '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -24 24 24"><path fill="none" stroke="#333333" stroke-width="2" d="M2 -22L22 -2H2Z"/></svg>',
  "assets/icons/sun-horizon.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path d=\"M2 2H22V22H2Z\"/></svg>\n",
  "assets/icons/moon.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path d=\"M12 2L22 22H2Z\"/></svg>\n"
  });
  expect(result.exitCode, result.stdout.toString()).toBe(0);
  await visit(readFileSync(join(out, 'index.html'), 'utf8'), async (page, url) => {
    await page.goto(url.href);
    expect(await page.getByRole('img', {name:'Sunrise'}).count()).toBe(1);
    const mark = page.getByRole('img', {name:'Mark'});
    const {data, width} = decodePng(await mark.screenshot());
    const pixel = (x, y) => {
      const i = 4 * (y * width + x);
      return Array.from(data.subarray(i, i + 3));
    };
    expect(pixel(2, 12)).toEqual([18, 52, 86]);
    expect(pixel(6, 12)).toEqual([255, 255, 255]);
    const path = page.getByTestId('bar').locator('path');
    expect(await path.getAttribute('d')).toBe('M2 2H22V22H2Z');
    const alias = page.getByTestId('alias').locator('path');
    const close = await alias.getAttribute('d');
    const preview = page.getByRole('img', {name:'Preview'});
    expect(await preview.getAttribute('src')).toBe('/preview.png');
    const shift = () => page.getByTestId('label').evaluate(el => getComputedStyle(el).translate);
    expect(await shift()).toBe('-50%');
    const grow = page.getByRole('button', {name: 'Grow'});
    expect(await grow.locator('img').getAttribute('aria-hidden')).toBeNull();
    await grow.click();
    const add = page.getByRole('button', {name: 'Add'});
    const change = page.getByRole('button', {name: 'Change'});
    for (const control of [grow, add, change]) {
      expect(await control.locator('svg').getAttribute('aria-hidden')).toBe('true');
    }
    expect(await mark.locator('path').getAttribute('d')).toBe('M12 2L22 22H2Z');
    expect(await mark.evaluate(el => getComputedStyle(el).maskImage)).toBe('none');
    expect(await path.getAttribute('d')).toBe('M12 2L22 22H2Z');
    expect(await preview.locator('path').getAttribute('d')).toBe('M12 2L22 22H2Z');
    expect(await alias.getAttribute('d')).toBe(close);
    await page.getByRole('button', {name:'Unknown icon'}).click();
    expect(await preview.locator('path').getAttribute('d')).toBe('M12 2L22 22H2Z');
    expect(await shift()).toBe('2px -50%');
    const color = () => path.evaluate(el => getComputedStyle(el).color);
    expect(await color()).toBe('rgb(18, 52, 86)');
    await page.getByRole('textbox').fill('#abcDEF');
    expect(await color()).toBe('rgb(171, 205, 239)');
    await page.getByRole('textbox').fill('#000000;display:none');
    expect(await color()).toBe('rgb(171, 205, 239)');
  }, path => {
    if (/^\/assets\/icons\/mark\.[a-f0-9]{12}\.svg$/.test(path)) {
      return new Response(readFileSync(join(out, path)), {headers:{'content-type':'image/svg+xml'}});
    }
  });
}

export async function templateImages(build, visit, engine) {
  const app = {id: 'dev.exact.badges', name: 'Badges'};
  const web_image_templates = {stamp: 'assets/stamp.svg', seal: 'assets/seal.png'};
  const data = new Uint8Array(8 * 4 * 4);
  for (let i = 0; i < 32; i++) {
    const alpha = i % 8 < 2 ? 255 : i % 8 < 5 ? 0 : 128;
    data.set([0, 0, 255, alpha], i * 4);
  }
  const files = {
    'app.json': JSON.stringify({app, web_image_templates}),
    'assets/stamp.svg': '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><circle cx="4" cy="8" r="3.5" fill="red"/><path d="M20 0h12v16H20z" fill="red" fill-opacity=".5"/></svg>',
    'assets/seal.png': encodePng({width: 8, height: 4, data}),
  };
  const file = (out, path) => /^\/assets\/(stamp|seal)\.[a-f0-9]{12}\.(svg|png)$/.test(path)
    ? new Response(Bun.file(join(out, path))) : undefined;
  const {result, out} = build('badges-' + engine, `style Ink:
  -exact-tint-color="currentColor"
component App:
  state full = false
  state other = false
  state ink = "#0000ff"
  action flip:
    full = !full
    ink = "#ffff00"
  action choose:
    other = !other
  view:
    column align-items="start":
      row background-color="#ffffff" testId="badges":
        image (other ? "seal" : "stamp") width=32 height=32 color="#008000" -exact-tint-color=(full ? "unset" : "currentColor") alt="Badge"
        image "seal" width=32 height=32 color="#008000" style=[full ? none : Ink] alt="Seal"
        image "stamp" width=32 height=32 color=ink -exact-tint-color="#ff00ff" alt="Fixed tint"
      button "Change" press=flip
      button aria-label="Choose" press=choose:
        image (other ? "stamp" : "seal") width=32 height=16
`, false, files);
  expect(result.exitCode, result.stdout.toString()).toBe(0);
  await visit(readFileSync(join(out, 'index.html'), 'utf8'), async (page, url) => {
    await page.goto(url.href);
    const choose = page.getByRole('button', {name: 'Choose'});
    const change = page.getByRole('button', {name: 'Change'});
    // Each badge is opaque, then clear, then half transparent over white.
    const expectInks = async (...inks) => {
      const {data, width} = decodePng(await page.getByTestId('badges').screenshot());
      inks.forEach((ink, badge) => [[3, 1], [14, 0], [27, .5]].forEach(([x, alpha]) => {
        const offset = 4 * (16 * width + 32 * badge + x);
        ink.forEach((channel, i) => {
          const wanted = 255 + (channel - 255) * alpha;
          expect(Math.abs(data[offset + i] - wanted), `badge ${badge} at ${x}`).toBeLessThan(3);
        });
      }));
    };
    const green = [0, 128, 0], red = [255, 0, 0], blue = [0, 0, 255], pink = [255, 0, 255];
    await expectInks(green, green, pink);
    await change.click();
    await expectInks(red, blue, pink);
    await choose.click();
    await expectInks(blue, blue, pink);
    await change.click();
    await expectInks(green, green, pink);
    expect(await choose.locator(':scope > svg').getAttribute('aria-hidden')).toBe('true');
    expect(await page.getByRole('img', {name: 'Badge'}).count()).toBe(1);
  }, path => file(out, path));

  // With a portable icon, a name that exists only at run time can be a template, an icon or a URL.
  const names = build('badge-names-' + engine, `component App:
  state name = "stamp"
  action edit(value: string):
    name = value
  view:
    column:
      input value=name input=edit aria-label="Name"
      image name width=32 height=16 alt="Badge"
      image (name.startsWith("/") ? "symbol:icon.sun" : name) width=32 height=16 -exact-tint-color="#ff00ff" alt="Tinted"
`, false, {
    ...files,
    'app.forma': `forma badges
icons
  icon.sun = icon(sf "sunrise.fill", svg "icons/sun.svg")
`,
    'assets/icons/sun.svg': '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M2 2H22V22H2Z"/></svg>\n',
  });
  expect(names.result.exitCode, names.result.stdout.toString()).toBe(0);
  await visit(readFileSync(join(names.out, 'index.html'), 'utf8'), async (page, url) => {
    await page.goto(url.href);
    const badge = page.getByRole('img', {name: 'Badge'});
    const tinted = page.getByRole('img', {name: 'Tinted'});
    expect(await badge.locator('image').getAttribute('href')).toMatch(/stamp/);
    await page.getByRole('textbox').fill('seal');
    expect(await badge.locator('image').getAttribute('href')).toMatch(/seal/);
    const {data, width} = decodePng(await tinted.screenshot());
    const inside = 4 * (8 * width + 3);
    expect(Array.from(data.subarray(inside, inside + 3))).toEqual([255, 0, 255]);
    await page.getByRole('textbox').fill('/photo.png');
    expect(await badge.getAttribute('src')).toBe('/photo.png');
    expect(await tinted.locator('path').count()).toBe(1);
  }, path => file(names.out, path));

  // This page has no other changing styles or rows.
  const choice = build('badge-choice-' + engine, `component App:
  state other = false
  action choose:
    other = !other
  view:
    column:
      image (other ? "seal" : "stamp") width=32 height=16 alt="Badge"
      button "Choose" press=choose
`, false, files);
  expect(choice.result.exitCode, choice.result.stdout.toString()).toBe(0);
  await visit(readFileSync(join(choice.out, 'index.html'), 'utf8'), async (page, url) => {
    await page.goto(url.href);
    const shown = () => page.getByRole('img', {name: 'Badge'}).locator('image').getAttribute('href');
    expect(await shown()).toMatch(/stamp/);
    await page.getByRole('button', {name: 'Choose'}).click();
    expect(await shown()).toMatch(/seal/);
  }, path => file(choice.out, path));
}
