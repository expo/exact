import {expect, test} from 'bun:test';
import {mkdtempSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {byTestId} from './dialog-regressions.mjs';

// Each command opens the other page and then reveals something on it. `show` stays.
const commands = {
  show: 'scrollIntoView("mark", block="start")',
  reveal: 'scrollIntoView("mark", block="start")',
  row: 'scrollIntoView("rows", 30, block="start")',
  enter: 'scrollIntoView("rows", 30, block="start")\n    focus("row-30")',
  clip: 'scrollIntoView("clipped", block="nearest")\n    scrollBy("clip", 0, 90)',
};
const names = Object.keys(commands);
const each = line => names.map(name => line(name) + '\n').join('');
const source = `routes nav
  home "/" Page
    render=build
  far "/far" Page
    render=build
  notfound Page
    render=build
component App
  provide
${each(name => `    ${name} = ${name}`)}${each(name => `  action ${name}\n${name === 'show' ? '' : '    nav = push(nav, path("far"))\n'}    ${commands[name]}`)}  view
    column
      outlet
component Page
  inject
${each(name => `    ${name}: action`)}  view
    column
${each(name => `      button "${name}" press=${name} testId="${name}"`)}      column id="box" testId="box" height=120 overflow-y="auto"
        box height=300 flex-shrink=0
        text "Mark" id="mark"
        box height=300 flex-shrink=0
      column id="clip" testId="clip-box" height=120 overflow="hidden"
        box height=300 flex-shrink=0
        text "Clipped" id="clipped"
        box height=300 flex-shrink=0
      list id="rows" testId="rows" virtualized=true estimated-item-height=40 height="200px"
        for row in range(60) key=row
          button row.toString() press=show id=\`row-\${row}\` height="40px"
`;

// A page long enough that its navigation code loads with the first link.
const paragraphs = name => Array.from({length:45}, (_, i) =>
  `        text "${name} paragraph ${i}, long enough for a file."\n`).join('');
const deferredSource = `routes nav
  home "/"
  second "/second"
component App
  derive page = top(nav).name
  action show
    scrollIntoView("mark", block="start")
  action follow(url: string)
    nav = go(nav, url)
  view
    column navigationKey=\`\${top(nav).id}\` navigate=follow
      if page == "home"
        link "Second" href="/second"
        button "Show" press=show testId="show"
        column id="box" testId="box" height=120 overflow-y="auto"
          box height=300 flex-shrink=0
          text "Mark" id="mark"
          box height=300 flex-shrink=0
${paragraphs('Home')}      if page == "second"
        link "Home" href="/"
${paragraphs('Second')}`;

// A page is placed in the frame after it opens. Each case holds that frame until the command
// has run.
const head = `<head><script>{const frame=requestAnimationFrame,held=[];
  globalThis.hold=()=>{globalThis.requestAnimationFrame=run=>held.push(run)};
  globalThis.release=()=>{globalThis.requestAnimationFrame=frame;for(const run of held.splice(0))frame(run);
    return new Promise(done=>frame(()=>frame(done)))};hold();
  const reveal=Element.prototype.scrollIntoView;globalThis.reveals=0;
  Element.prototype.scrollIntoView=function(options){reveals++;reveal.call(this,options)}}</script>`;
const held = html => html.replace('<head>', head);

const root = `(document.getElementById('host')?.shadowRoot ?? document)`;
const run = ({evaluate}, command, box) => evaluate(`(async()=>{
  ${root}.querySelector('${byTestId(command)}').click();
  await release();
  return [Math.round(${root}.querySelector('${byTestId(box)}').scrollTop), document.activeElement.id];
})()`);

const cases = [['reveal', 'box', 300, ''], ['row', 'rows', 1200, ''], ['enter', 'rows', 1200, 'row-30']];

export function registerScrollCommands({modes, page, publisher, temp}) {
  for (const mode of modes)
    test(`${mode} a reveal keeps its place on the page that it opened`, async () => {
      for (const [command, box, place, focused] of cases)
        await page(mode, source, async p => {
          await p.evaluate('release().then(hold)');
          expect(await run(p, command, box), command).toEqual([place, focused]);
        }, {seed:held});
    });

  test('the placement undoes a reveal that is not repeated', async () => {
    for (const [command, box] of cases)
      await page('release', source, async p => {
        await p.evaluate('release().then(hold)');
        expect((await run(p, command, box))[0], command).toBe(0);
      }, {seed:html => held(html).replace('r._reveals?.push(', 'void(')});
  });

  test('a reveal is repeated once, and not after input or a placement that moved nothing', async () => {
    const reveal = `${root}.querySelector('${byTestId('reveal')}').click()`;
    const input = `dispatchEvent(new WheelEvent('wheel'))`;
    for (const [action, count, box] of [
      [reveal, 2, 'box'],
      [`${reveal};${input}`, 1, 'box'],
      [`${root}.querySelector('${byTestId('clip')}').click()`, 1, 'clip-box'],
    ])
      await page('release', source, async p => {
        expect(await p.evaluate(`(async()=>{
          await release();
          hold();
          ${action};
          const node = ${root}.querySelector('${byTestId(box)}'), place = node.scrollTop;
          await release();
          return [reveals, place > 0, node.scrollTop - place];
        })()`), action).toEqual([count, true, 0]);
      }, {seed:held});
  });

  test('a reveal does not reach the page that the user returns to', async () => {
    await page('release', source, async p => {
      expect(await p.evaluate(`(async()=>{
        const box = () => ${root}.querySelector('${byTestId('box')}');
        await release();
        box().scrollTop = 200;
        await release();
        hold();
        ${root}.querySelector('${byTestId('reveal')}').click();
        await navigation.back().finished;
        await release();
        return box().scrollTop;
      })()`)).toBe(200);
    }, {seed:held});
  });

  test('a reveal works before and after the navigation code loads', async () => {
    await page('release', deferredSource, async p => {
      const loaded = `performance.getEntriesByType('resource').length`;
      const follow = name => p.evaluate(`(async()=>{
        const link = document.querySelector('a[href="${name}"]');
        link.click();
        while (link.isConnected) await new Promise(done => setTimeout(done));
        await release();
      })()`);
      const before = await p.evaluate(loaded);
      expect((await run(p, 'show', 'box'))[0]).toBe(300);
      await follow('/second');
      expect(await p.evaluate(loaded), 'the link loads the navigation code').toBeGreaterThan(before);
      await follow('/');
      expect((await run(p, 'show', 'box'))[0]).toBe(300);
    }, {seed:held});
  });

  test('an embedded app keeps a reveal that runs before its first frame', async () => {
    const app = mkdtempSync(join(temp(), 'embed-')), output = join(app, 'site');
    writeFileSync(join(app, 'app.json'), JSON.stringify({
      app:{id:'dev.exact.embed', name:'Embed'}, web_routes:{client_shell:true},
    }));
    writeFileSync(join(app, 'app.contract'), source.replaceAll('\n    render=build', ''));
    const args = ['--static-web', 'build', app, '--embed', '--out', output, '--json'];
    const built = Bun.spawnSync([publisher(), ...args]);
    expect(built.exitCode, built.stdout.toString()).toBe(0);
    const html = `<!doctype html>${head}</head><div id=host></div>
      <script type=module>import {mount} from '/index.js';mount(document.getElementById('host'));globalThis.mounted=true</script>`;
    await page('release', {html, output:resolve(output)}, async p => {
      await p.evaluate(`new Promise(done=>{const wait=()=>globalThis.mounted?done():setTimeout(wait);wait()})`);
      expect((await run(p, 'show', 'box'))[0]).toBe(300);
    });
  });
}
