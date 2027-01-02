import {expect, test} from 'bun:test';
import {exerciseSource} from './support/exercise-source.mjs';

const editor = `
component Editor:
  state draft = "hi"
  resource size = count(draft) as shape number else empty()
  view:
    column:
      input bind=draft aria-label="Draft"
      text \`Length: \${size}\`
`;
const app = (view, rest = editor) => `enum Mode = Open | Closed
component App:
  state shown = true
  action toggle:
    shown = !shown
  view:
    column:
      button "Toggle" press=toggle
      ${view.replaceAll('\n', '\n      ')}
${rest}`;
const forwards = `
component Wrapper:
  state draft = "hi"
  view:
    column:
      input bind=draft aria-label="Draft"
      Size(value=draft)
component Size(value: string):
  resource size = count(value) as shape number else empty()
  view:
    text \`Length: \${size}\`
`;
const routed = `routes nav:
  home "/"
  other "/other"

component App:
  view:
    column:
      link "Other" href="/other"
      link "Home" href="/"
      if top(nav).name == "home":
        Editor()
${editor}`;
const story = `
component Story:
  view:
    column:
      Editor() key="editor"
${editor}`;

// Each case closes the arm and opens it. In the second, another editor takes its place.
const cases = {
  'an if': app('if shown:\n  Editor()'),
  'two arms': app('if shown:\n  Editor()\nelse:\n  Editor()'),
  'a match': app('match (shown ? Mode.Open : Mode.Closed):\n  Open:\n    Editor()\n  Closed:\n    text "Closed"'),
  'an optional match': app('match (shown ? some("a") : none):\n  some(v):\n    Editor()\n  none:\n    text "None"'),
  'an arm of the open route': routed,
  'two levels of arms': app('if shown || !shown:\n  if shown:\n    Editor()'),
  'a component that passes its state on': app('if shown:\n  Wrapper()', forwards),
  'a keyed call inside a keyed call': app('if shown:\n  Story() key="story"', story),
};

for (const [place, source] of Object.entries(cases)) test(`a read in ${place} follows its own draft`, async () => {
  const manifest = {app:{id:'dev.exact.edits', name:'Edits'}, modules:['app-sources']};
  const files = {'app.ts':'export function count(s: string) { return s.length }\n'};
  await exerciseSource(source, [[], ['--dev']], async (page, {click, edit, show}) => {
    await page.goto('https://app.test/');
    await show('Length: 2');
    await edit('Draft').fill('abcd');
    await show('Length: 4');
    const press = name => source === routed
      ? page.getByRole('link', {name, exact:true}).click() : click('Toggle');
    await press('Other');
    if (place === 'two arms') await show('Length: 2');
    else await edit('Draft').waitFor({state:'detached'});
    await press('Home');
    await show('Length: 2');
    expect(await edit('Draft').inputValue()).toBe('hi');
    await edit('Draft').fill('abc');
    await show('Length: 3');
  }, manifest, files);
}, 30000);
