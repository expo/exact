import {expect, test} from 'bun:test';
import {mkdtempSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {byTestId} from './dialog-regressions.mjs';

// Each command opens the other page and then scrolls something on it. `show` and `bump` stay.
const commands = {
  show: 'scrollIntoView("mark", block="start")',
  bump: 'scrollBy("box", 0, 90)',
  reveal: 'scrollIntoView("mark", block="start")',
  nudge: 'scrollBy("box", 0, 90)',
  row: 'scrollIntoView("rows", 30, block="start")',
  bound: 'opened = true\n    scrollBy("bound", 0, 90)',
};
const stays = ['show', 'bump'];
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
  state opened = false
  provide
    opened = opened
${each(name => `    ${name} = ${name}`)}${each(name => `  action ${name}\n${stays.includes(name) ? '' : '    nav = push(nav, path("far"))\n'}    ${commands[name]}`)}  view
    column
      outlet
component Page
  inject
    opened: bool
${each(name => `    ${name}: action`)}  view
    column
${each(name => `      button "${name}" press=${name} testId="${name}"`)}      column id="box" testId="box" height=120 overflow-y="auto"
        box height=300 flex-shrink=0
        text "Mark" id="mark"
        box height=300 flex-shrink=0
      list id="rows" testId="rows" virtualized=true estimated-item-height=40 height="200px"
        for row in range(60) key=row
          text row.toString() height="40px"
      if opened
        column id="bound" testId="bound-box" height=120 overflow-y="auto" scrollTop=200
          box height=900 flex-shrink=0
`;

// A page long enough that its navigation code loads with the first link.
const paragraphs = name => Array.from({length:45}, (_, i) =>
  `        text "${name} paragraph ${i}, long enough for a file."\n`).join('');
const deferredSource = `routes nav
  home "/"
  second "/second"
component App
  derive page = top(nav).name
  action bump
    scrollBy("box", 0, 90)
  action follow(url: string)
    nav = go(nav, url)
  view
    column navigationKey=\`\${top(nav).id}\` navigate=follow
      if page == "home"
        link "Second" href="/second"
        button "Bump" press=bump testId="bump"
        column id="box" testId="box" height=120 overflow-y="auto"
          box height=600 flex-shrink=0
${paragraphs('Home')}      if page == "second"
        link "Home" href="/"
${paragraphs('Second')}`;

// A page is placed in the frame after it opens. Each case holds that frame until the command
// has run.
const head = `<head><script>{const frame=requestAnimationFrame,held=[];
  globalThis.hold=()=>{globalThis.requestAnimationFrame=run=>held.push(run)};
  globalThis.release=()=>{globalThis.requestAnimationFrame=frame;for(const run of held.splice(0))frame(run);
    return new Promise(done=>frame(()=>frame(done)))};hold()}</script>`;
const held = html => html.replace('<head>', head);

const root = `(document.getElementById('host')?.shadowRoot ?? document)`;
const run = ({evaluate}, command, box) => evaluate(`(async()=>{
  ${root}.querySelector('${byTestId(command)}').click();
  await release();
  return Math.round(${root}.querySelector('${byTestId(box)}').scrollTop);
})()`);

const cases = [['reveal', 'box', 300], ['nudge', 'box', 90], ['row', 'rows', 1200], ['bound', 'bound-box', 290]];

export function registerScrollCommands({modes, page, publisher, temp}) {
  for (const mode of modes)
    test(`${mode} a command that scrolls keeps its place after a navigation`, async () => {
      for (const [command, box, place] of cases)
        await page(mode, source, async p => {
          await p.evaluate('release().then(hold)');
          expect(await run(p, command, box), command).toBe(place);
        }, {seed:held});
    });

  test('a command that does not wait for the placement loses the scroll', async () => {
    for (const [command, box, place] of cases)
      await page('release', source, async p => {
        await p.evaluate('release().then(hold)');
        expect(await run(p, command, box), command).not.toBe(place);
      }, {seed:html => held(html).replace('if(r._after&&', 'if(0&&')});
  });

  test('a relative scroll starts at the position that the page restores', async () => {
    await page('release', source, async p => {
      const before = await p.evaluate(`(async()=>{
        const box = () => ${root}.querySelector('${byTestId('box')}');
        await release();
        box().scrollTop = 200;
        await release();
        ${root}.querySelector('${byTestId('nudge')}').click();
        await release();
        hold();
        await navigation.back().finished;
        return box().scrollTop;
      })()`);
      expect(before, 'the frame that restores the page still waits').not.toBe(200);
      expect(await run(p, 'bump', 'box')).toBe(290);
    }, {seed:held});
  });

  test('commands work before and after the navigation code loads', async () => {
    await page('release', deferredSource, async p => {
      const loaded = `performance.getEntriesByType('resource').length`;
      const follow = name => p.evaluate(`(async()=>{
        document.querySelector('a[href="${name}"]').click();
        while (location.pathname !== '${name}') await new Promise(done => setTimeout(done));
        await release();
      })()`);
      const before = await p.evaluate(loaded);
      expect(await run(p, 'bump', 'box')).toBe(90);
      await follow('/second');
      expect(await p.evaluate(loaded), 'the link loads the navigation code').toBeGreaterThan(before);
      await follow('/');
      expect(await run(p, 'bump', 'box')).toBe(90);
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
      expect(await run(p, 'show', 'box')).toBe(300);
    });
  });
}
