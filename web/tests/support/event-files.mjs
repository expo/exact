// Files that a person drags into a page, shares from it or saves out of it.
import {expect,test} from 'bun:test';
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {dragInput,engine,offersFiles,published} from './event-pages.mjs';

test('a leave that a new target causes cannot cancel its entry', async () => {
  await published(`component App:
  state log = ""
  action cancel(id: string, step: string):
    preventDefault()
    log = log + " " + step + " " + id
  action note(id: string, step: string):
    log = log + " " + step + " " + id
  view:
    column:
      Zone(id="first", moved=cancel("first"))
      Zone(id="second", moved=note("second"))
      text log testId="log"
component Zone(id: string, moved: action(string)):
  view:
    column testId=id dropAccept="text/plain" dragenter=moved("enter") dragleave=moved("leave") drop=moved("drop"):
      text id
`, async page => {
    const canceled = await page.evaluate(() => {
      const dataTransfer = new DataTransfer();
      dataTransfer.setData('text/plain', 'text');
      return ['first', 'second', 'first'].map(id => !document.querySelector(`[data-testid=${id}]`)
        .dispatchEvent(new DragEvent('dragenter', {dataTransfer, bubbles: true, cancelable: true})));
    });
    expect(canceled).toEqual([true, false, true]);
    expect(await page.getByTestId('log').textContent())
      .toBe(' enter first leave first enter second leave second enter first');
  }, undefined, [
    ['$f[0](p0);})("leave")', '$f[0](p0,e);})("leave")'],
  ]);
}, 60000);

test('a file drag enters and leaves each drop target once, and a drop leaves only the others', async () => {
  await published(`component App:
  state log = ""
  state over = false
  action enter(zone: string, e: DragEvent):
    log = log + "+" + zone + (zone == "inner" ? "@" + e.offsetX.toString() + "," + e.offsetY.toString() + (e.types.includes("Files") ? "F" : "") + e.files.length.toString() : "")
    over = true
  action leave(zone: string):
    log = log + "-" + zone
    over = false
  action receive(zone: string, e: DragEvent):
    preventDefault()
    log = log + "!" + zone + e.files.map(f => f.path + " " + f.type + " " + f.size.toString()).join(",") + ":" + e.dropEffect
  action clear:
    log = ""
  view:
    column gap=20:
      column testId="outer" padding=20 width=300 dragenter=enter("outer") dragleave=leave("outer"):
        box height=30 testId="edge"
        column testId="inner" height=200 dragenter=enter("inner") dragleave=leave("inner") drop=receive("inner"):
          if over:
            text "Drop it here"
          else:
            text "Waiting"
          box height=60 testId="child"
      text log testId="log"
      button "Clear" press=clear
`, async (top, app) => {
    // Leaving the frame leaves the page, which the browser reports as it does at a window's edge.
    await top.route('https://app.test/frame', route => route.fulfill({contentType: 'text/html', body:
      '<p data-testid="outside">Outside</p><iframe src="/" width="600" height="400"></iframe>'}));
    await top.goto('https://app.test/frame');
    const page = top.frames()[1];
    await page.getByTestId('edge').waitFor();
    const input = await dragInput(top, page);
    const drag = async (type, id, x, y, data = {files: [join(app, 'a.pdf')]}) => {
      const box = await (id === 'outside' ? top : page).getByTestId(id).boundingBox();
      await input(type, box.x + x, box.y + y, data);
    };
    const logged = async pattern => {
      await page.waitForFunction(pattern => new RegExp(`^${pattern}$`).test(
        document.querySelector('[data-testid=log]').textContent), pattern);
      // A real press would end the drag.
      await page.getByRole('button', {name: 'Clear'}).dispatchEvent('click');
    };
    // The outer element has no drop of its own, so its edge takes no files.
    await drag('dragEnter', 'edge', 5, 5);
    await drag('dragOver', 'edge', 6, 6);
    await logged('');
    await drag('dragOver', 'inner', 30, 8);
    await drag('dragOver', 'inner', 31, 8);
    await drag('dragOver', 'child', 20, 20);
    await drag('dragOver', 'child', 25, 25);
    await drag('dragOver', 'inner', 12, 150);
    await logged('\\+outer\\+inner@30,8F0');
    await drag('dragOver', 'edge', 5, 5);
    await logged('-inner-outer');
    // `enter` replaces the text under the pointer, so the browser leaves a detached element.
    for (const id of ['child', 'inner']) {
      await drag('dragOver', id, 5, 5);
      await page.getByText('Drop it here').waitFor();
      // Firefox does not leave a detached element. It enters the new one at the next move.
      if (engine === 'firefox') await drag('dragOver', id, 6, 6);
      await drag('dragOver', 'outside', 5, 5);
      await logged(String.raw`\+outer\+inner@\S+F0-inner-outer`);
    }
    await drag('dragOver', 'edge', 5, 5);
    await drag('dragOver', 'child', 5, 5);
    await drag('drop', 'child', 5, 5);
    // WebKit names no effect that the page has not set.
    const effect = engine === 'webkit' ? 'none' : 'copy';
    await logged(String.raw`\+outer\+inner@\S+F0-outer!innerpicked:a\.pdf application/pdf \d+:${effect}`);
    const text = {texts: [['text/plain', 'words']]};
    await drag('dragEnter', 'child', 5, 5, text);
    await drag('dragOver', 'inner', 12, 150, text);
    await logged('');
  }, `export const implementation = () => ({
    pickFiles: files => files.map(f => ({path: 'picked:' + f.name, name: f.name, type: f.type, size: f.size})),
  });`, [
    ['if (e.target === dragAt) ', ''],
    ["e.target.addEventListener('dragleave', dragLeft);", "r.addEventListener('dragleave', dragLeft, true);"],
    ['n !== taker && ', ''],
    ['drops ? path : []', 'path'],
    ["if (!e.dataTransfer?.types.includes('Files')) return;", ''],
  ], {init: offersFiles});
}, 60000);

const named = `export const implementation = () => ({
  pickFiles: files => Array.from(files, f => ({path: 'picked:' + f.name, name: f.name, type: f.type, size: f.size, width: 7})),
});`;

test('a drop target takes what its list names, and the page keeps the other files', async () => {
  await published(`fn told(files: Picked[]) -> string = files.map(f => f.path + "|" + f.name + "|" + f.type + "|" + f.size.toString() + "|" + (f.width ?? 0).toString() + "|" + (f.height ?? 0).toString()).join(",")

component App:
  state log = ""
  action note(what: string):
    log = log + what + ";"
  action picked(files: Picked[]):
    log = log + told(files)
  action got(zone: string, e: DragEvent):
    log = log + "!" + zone + " " + told(e.files) + e.items.map(i => i.index.toString() + i.type + "=" + i.data).join(",")
  action clear:
    log = ""
  view:
    column gap=8:
      column testId="outer" padding=12 dropAccept=" Image/*, .CSV" dragenter=note("+outer") dragleave=note("-outer") drop=got("outer"):
        text "Pictures and tables" testId="edge"
        column testId="inner" dropAccept="application/pdf" dragenter=note("+inner") dragleave=note("-inner") drop=got("inner"):
          text "Documents"
      column testId="words" dropAccept="text/plain, text/uri-list" dragenter=note("+words") dragleave=note("-words") drop=got("words"):
        text "Words"
        input aria-label="Name"
        column testId="any" drop=got("any"):
          text "Any file"
      column testId="both" dropAccept="text/plain,.txt" drop=got("both"):
        text "Words and files"
      text "Beside" testId="beside"
      input type="file" aria-label="Upload" change=picked
      text log testId="log"
      button "Clear" press=clear
`, async page => {
    const png = ['a.PNG', 'image/png'], csv = ['a.CSV', ''], pdf = ['a.pdf', 'application/pdf'], txt = ['a.txt', 'text/plain'];
    // Whether the page takes the drag, and what the cursor says.
    const drag = (type, target, files, texts = {}) => page.locator(target).evaluate((node, [type, files, texts]) => {
      const dataTransfer = new DataTransfer();
      for (const [name, type] of files) dataTransfer.items.add(new File(['abc'], name, {type}));
      for (const [type, text] of Object.entries(texts)) dataTransfer.setData(type, text);
      // A made transfer keeps no effect that a page sets.
      Object.defineProperty(dataTransfer, 'dropEffect', {value: 'copy', writable: true});
      const event = new DragEvent(type, {bubbles: true, cancelable: true, composed: true, dataTransfer});
      node.dispatchEvent(event);
      return [event.defaultPrevented, dataTransfer.dropEffect];
    }, [type, files, texts]);
    const id = name => `[data-testid=${name}]`;
    const heard = async (target, ...offer) => {
      const [, over] = [await drag('dragenter', target, ...offer), await drag('dragover', target, ...offer)];
      const drop = await drag('drop', target, ...offer);
      await page.waitForTimeout(30);
      const log = await page.getByTestId('log').textContent();
      await page.getByRole('button', {name: 'Clear'}).click();
      return [over.join(), drop.join(), log];
    };
    const taken = 'true,copy', refused = 'true,none', left = 'false,copy';
    const record = (name, type) => `picked:${name}|${name}|${type}|3|7|0`;
    expect(await heard(id('edge'), [png])).toEqual([taken, taken, `+outer;!outer ${record(...png)}`]);
    expect(await heard(id('edge'), [png, csv])).toEqual(
      [taken, taken, `+outer;!outer ${record(...png)},${record(...csv)}`]);
    // The browser tells no name during a drag, so an ending can only be checked at the drop.
    expect(await heard(id('edge'), [png, pdf])).toEqual([taken, refused, '+outer;-outer;']);
    // Nor does it know the type of every file.
    expect(await heard(id('inner'), [['notes', '']])).toEqual([taken, refused, '+outer;+inner;-inner;-outer;']);
    expect(await heard(id('inner'), [pdf, png])).toEqual([refused, refused, '']);
    // The nearest target decides, and its refusal does not reach the one around it.
    expect(await heard(id('inner'), [png])).toEqual([refused, refused, '']);
    expect(await heard(id('inner'), [pdf])).toEqual([taken, taken, `+outer;+inner;-outer;!inner ${record(...pdf)}`]);
    // A target around it hears nothing of a drag that it does not take itself.
    expect(await heard(id('any'), [pdf])).toEqual([taken, taken, `!any ${record(...pdf)}`]);
    const link = {'text/plain': 'Exact', 'text/uri-list': 'https://exact.example/'};
    expect(await heard(id('words'), [], link)).toEqual(
      [taken, taken, '+words;!words 0text/plain=Exact,1text/uri-list=https://exact.example/']);
    expect(await heard(id('words'), [txt])).toEqual([refused, refused, '']);
    expect(await heard(id('both'), [txt])).toEqual([taken, taken, `!both ${record(...txt)}`]);
    expect(await heard(id('both'), [], {'text/plain': 'Exact'})).toEqual([taken, taken, '!both 0text/plain=Exact']);
    expect(await heard(id('edge'), [], {'text/plain': 'Exact'})).toEqual([left, left, '']);
    // A field keeps text, and the browser puts the file into the file input.
    expect(await heard('[aria-label=Name]', [], {'text/plain': 'Exact'})).toEqual([left, left, '']);
    expect(await heard('[aria-label=Name]', [txt])).toEqual([refused, refused, '']);
    expect(await heard('[aria-label=Upload]', [png])).toEqual([left, left, '']);
    expect(await heard(id('beside'), [png])).toEqual([refused, refused, '']);
    expect(await heard('html', [png])).toEqual([refused, refused, '']);
    expect(await heard('html', [], {'text/plain': 'Exact'})).toEqual([left, left, '']);
    await page.getByLabel('Upload').setInputFiles({name: png[0], mimeType: png[1], buffer: Buffer.from('abc')});
    await page.getByTestId('log').filter({hasText: 'picked:'}).waitFor();
    expect(await page.getByTestId('log').textContent()).toBe(record(...png));
  }, named, [
    ['drops ??= fits;', 'drops ||= fits;'],
    ['if (fits) path.push(n);', 'path.push(n);'],
    ['if (taker && !dropFits(e, taker)) taker = null;', ''],
    ['(e._drop??=n)===n&&', ''],
    [' || !drop && !type', ''],
    ["(e.target.closest ? e.target : e.target.parentElement).closest('input,textarea,[contenteditable]') ? [] :", ''],
    ['.filter(token => !dropTexts.includes(token))', ''],
    ["e.composedPath()[0].closest?.('input[type=file]')", 'false'],
    ["e.dataTransfer.dropEffect = 'none';", ''],
  ]);
}, 60000);

test('an embedded app leaves the files that are dropped outside it to its page', async () => {
  await published(`component App:
  state got = false
  action take:
    got = true
  view:
    column:
      column testId="zone" drop=take:
        text "Zone"
      text (got ? "Taken" : "Empty") testId="beside"
`, async page => {
    const cancelled = selector => page.locator(selector).evaluate(node => {
      const dataTransfer = new DataTransfer();
      dataTransfer.items.add(new File(['abc'], 'a.png', {type: 'image/png'}));
      const event = new DragEvent('drop', {bubbles: true, cancelable: true, composed: true, dataTransfer});
      node.dispatchEvent(event);
      return event.defaultPrevented;
    });
    await page.getByText('Empty').waitFor();
    expect(await cancelled('[data-testid=beside]')).toBe(true);
    expect(await cancelled('#page')).toBe(false);
    expect(await cancelled('[data-testid=zone]')).toBe(true);
    await page.getByText('Taken').waitFor();
  }, null, [['(r === document.body ? window : r)', 'window']], {host: `<p id=page>Page</p><div id=app></div>
    <script type=module>import {mount} from "/index.js"; mount(document.getElementById("app"), {});</script>`});
}, 60000);

test('a file dropped where no target takes it leaves the page open', async () => {
  await published(`component App:
  state log = "none"
  action got(e: DragEvent):
    log = e.files.map(f => f.name).join(",")
  view:
    column gap=8:
      column testId="tables" height=60 dropAccept=".csv" drop=got:
        text "Tables"
      text "Beside" testId="beside"
      text log testId="log"
`, async (page, app) => {
    const input = await dragInput(page);
    const drop = async (id, name) => {
      const {x, y} = await page.getByTestId(id).boundingBox();
      writeFileSync(join(app, name), 'x');
      for (const type of ['dragEnter', 'dragOver', 'drop']) await input(type, x + 5, y + 5, {files: [join(app, name)]});
      await page.waitForTimeout(100);
    };
    for (const [id, name] of [['beside', 'a.png'], ['tables', 'a.png'], ['beside', 'a.csv']]) {
      await drop(id, name);
      expect([page.context().pages().length, page.url(), await page.getByTestId('log').textContent()])
        .toEqual([1, 'https://app.test/', 'none']);
    }
    await drop('tables', 'a.csv');
    await page.getByText('a.csv').waitFor();
  }, named, [["for (const type of ['dragover', 'drop']) ", 'for (const type of []) ']], {init: offersFiles});
}, 60000);

test('a drop that the app cannot take leaves its target', async () => {
  await published(`component App:
  state over = false
  state taken = 0
  action enter:
    over = true
  action leave:
    over = false
  action receive(e: DragEvent):
    over = false
    taken = e.files.length
  action pasted(e: ClipboardEvent):
    taken = e.files.length
  view:
    column testId="zone" height=100 dragenter=enter dragleave=leave drop=receive:
      text (over ? "Drop it here" : \`Received \${taken}\`) testId="state"
      textarea dragleave=leave paste=pasted aria-label="Note"
`, async (page, app, errors) => {
    const input = await dragInput(page);
    const {x, y} = await page.getByTestId('zone').boundingBox();
    const failed = async (...reasons) => {
      for (const reason of reasons) {
        while (!errors.some(error => error.includes(reason))) await page.waitForEvent('pageerror');
      }
      errors.splice(0);
    };
    const drag = type => input(type, x + 5, y + 5, {files: [join(app, 'a.pdf')]});
    const refused = async (...reasons) => {
      for (const type of ['dragEnter', 'dragOver']) await drag(type);
      await page.getByText('Drop it here').waitFor();
      await drag('drop');
      await failed(...reasons);
      await page.getByText('Received 0').waitFor();
    };
    await refused('too many files');
    await refused('late');
    await refused('pickFiles must return an array');
    // A paste that fails says nothing about a drag.
    for (const type of ['dragEnter', 'dragOver']) await drag(type);
    await page.getByText('Drop it here').waitFor();
    await page.getByRole('textbox').evaluate(node => {
      const clipboardData = new DataTransfer();
      clipboardData.items.add(new File(['x'], 'a.pdf'));
      const event = new ClipboardEvent('paste', {cancelable: true});
      Object.defineProperty(event, 'clipboardData', {value: clipboardData});
      node.dispatchEvent(event);
    });
    await failed('no paste');
    expect(await page.getByTestId('state').textContent()).toBe('Drop it here');
    await page.route('**/exact-modules.*', route => route.abort());
    await page.reload();
    const unloaded = {chromium: 'Failed to fetch', firefox: 'error loading dynamically imported module',
      webkit: 'Importing a module script failed'}[engine];
    await failed(unloaded);
    await refused(unloaded);
  }, `let calls = 0;
export const implementation = () => ({pickFiles() {
  if (++calls === 2) return Promise.reject(Error('late'));
  if (calls === 3) return Promise.resolve('a.pdf');
  throw Error(calls === 1 ? 'too many files' : 'no paste');
}});`, [
    ['data.target._drag?.dragleave?.(data);', ''],
    ["if (!Array.isArray(picked)) throw Error('pickFiles must return an array');", ''],
    ['return function (event) { return (event.files.length ? take : handler).call(this, event); };',
      'return function (event) { return take.call(this, event).catch(error => {event.target._drag.dragleave(event); throw error;}); };'],
  ], {init: offersFiles});
}, 60000);

for (const takes of [true, false]) {
  test(`a person ${takes ? 'shares a file that the app holds' : 'saves the file where the browser shares none'}`, async () => {
    await published(`type Page = { canShareFiles: bool }
component App:
  resource page = exactPage() as shape Page
  state report = "app:/data/7"
  action send:
    if page.canShareFiles:
      share(title="Report", files=[report])
    else:
      saveFile("report", report, "Report.pdf")
  view:
    button (page.canShareFiles ? "Share" : "Download") press=send
`, async page => {
      await page.getByRole('button', {name: takes ? 'Share' : 'Download'}).click();
      await page.waitForFunction(() => window.shared ?? window.saved);
      expect(await page.evaluate(() => ({shared: window.shared, saved: window.saved}))).toEqual(takes
        ? {shared: [true, 'Report', 'Report.pdf', 'application/pdf', '%PDF-']} : {saved: [5, 'Report.pdf']});
    }, `const held = new Map([["app:/data/7", new File(["%PDF-"], "Report.pdf", { type: "application/pdf" })]])

export function shareFiles(paths: string[]) {
  return paths.map(path => held.get(path))
}
export function saveFile(path: string, name: string) {
  Object.assign(window, { saved: [held.get(path)?.size, name] })
}
`, [], {module: 'app.ts',
      // No headless browser has a share sheet, so this one records what would open it.
      init: `
        navigator.canShare = data => ${takes} && data.files.every(file => file instanceof File);
        navigator.share = async data => {
          const [file] = data.files;
          window.shared = [navigator.userActivation.isActive, data.title, file.name, file.type, await file.text()];
        };`});
  }, 30000);
}

test('a page whose only call to the app is a save gives it the file and its name', async () => {
  await published(`component App:
  state report = "app:/data/7"
  action save:
    saveFile("report", report, "Tea.pdf")
  view:
    button "Download" press=save
`, async page => {
    const [saved] = await Promise.all([page.waitForEvent('download'), page.getByRole('button').click()]);
    expect(saved.suggestedFilename()).toBe('Tea.pdf');
    expect(readFileSync(await saved.path(), 'utf8')).toBe('%PDF-7');
  }, `export function saveFile(path: string, name: string) {
  const link = document.createElement("a")
  link.href = URL.createObjectURL(new File(["%PDF-" + path.split("/").pop()], name))
  link.download = name
  link.click()
}
`, [], {module: 'app.ts'});
}, 30000);
