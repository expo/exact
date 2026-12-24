import {expect, test} from 'bun:test';
import {mkdtempSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {byTestId} from './dialog-regressions.mjs';

const names = ['show', 'reveal', 'nudge', 'enter'];
const source = `routes nav
  home "/" Page
    render=build
  far "/far" Page
    render=build
  notfound Page
    render=build
component App
  state note = ""
  provide
    note = note
    write = write
${names.map(name => `    ${name} = ${name}\n`).join('')}  action write(next: string)
    note = next
  action show
    scrollIntoView("mark", block="start")
  action reveal
    nav = push(nav, path("far"))
    scrollIntoView("mark", block="start")
  action nudge
    nav = push(nav, path("far"))
    scrollBy("box", 0, 90)
  action enter
    nav = push(nav, path("far"))
    focus("deep")
  view
    column
      outlet
component Page
  inject
    note: string
    write: action
${names.map(name => `    ${name}: action\n`).join('')}  view
    column
${names.map(name => `      button "${name}" press=${name} testId="${name}"\n`).join('')}      column id="box" testId="box" height=120 overflow-y="auto"
        box height=300 flex-shrink=0
        text "Mark" id="mark"
        box height=300 flex-shrink=0
      box height=3000 flex-shrink=0
      input id="deep" aria-label="Deep" value=note input=write
`;

// A page is placed in the frame after it opens. Each case holds that frame until the command
// has run.
const head = `<head><script>{const frame=requestAnimationFrame,held=[];
  globalThis.hold=()=>{globalThis.requestAnimationFrame=run=>held.push(run)};
  globalThis.release=()=>{globalThis.requestAnimationFrame=frame;for(const run of held.splice(0))frame(run);
    return new Promise(done=>frame(()=>frame(done)))};hold()}</script>`;

async function run({evaluate}, command) {
  return evaluate(`(async()=>{
    const root = document.getElementById('host')?.shadowRoot ?? document;
    root.querySelector('${byTestId(command)}').click();
    await release();
    return {box:root.querySelector('${byTestId('box')}').scrollTop, focused:${command === 'enter'}&&scrollY>2000};
  })()`);
}

const cases = [['reveal', 300], ['nudge', 90], ['enter', 0]];

export function registerScrollCommands({modes, page, publisher, temp}) {
  for (const mode of modes)
    test(`${mode} a command that scrolls keeps its place after a navigation`, async () => {
      for (const [command, box] of cases)
        await page(mode, source, async p => {
          await p.evaluate('release().then(hold)');
          expect(await run(p, command), command).toEqual({box, focused:command === 'enter'});
        }, {seed:html => html.replace('<head>', head)});
    });

  test('a page placed after its command loses the scroll', async () => {
    for (const [command] of cases)
      await page('release', source, async p => {
        await p.evaluate('release().then(hold)');
        expect(await run(p, command), command).toEqual({box:0, focused:false});
      }, {seed:html => html.replace('<head>', head).replace(/routeScrollSettle\(\);|routeScrollPending\?\.\(\);/g, '')});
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
      expect(await run(p, 'show')).toEqual({box:300, focused:false});
    });
  });
}
