import {afterAll, expect, test} from 'bun:test';
import {mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {publishedPage, until, webPublisher} from './support/browser.mjs';

const browser=await suiteBrowser();
afterAll(()=>browser.close());

const source=(tag,{routed=false}={})=>`${routed?'routes nav:\n  tab start "/"\n\n':''}decoration base color="#227799" background-color="#ffee88"
decoration mention color="light-dark(#d52052, #ff85ad)"
decoration tag background-color="currentcolor" color="#0000ff" text-decoration-line="underline"
decoration strike text-decoration-line="underline line-through"
component App:
  state note = "hi @sam 🌊"
  state shown = true
  state all = false
  derive at = note.indexOf("@")
  derive start = at < 0 ? note.length : at
  derive space = note.slice(start).indexOf(" ")
  derive end = space < 0 ? note.length : start + space
  derive mention = TextDecorationSpan(name="mention", start=start, end=end)
  derive layered = [TextDecorationSpan(name="base", start=0, end=6), mention, TextDecorationSpan(name="tag", start=5, end=99), TextDecorationSpan(name="strike", start=1, end=2), TextDecorationSpan(name="unknown", start=0, end=9)]
  action typed(value: string):
    note = value.replaceAll("!", "")
  action layer:
    all = true
  action show(value: bool):
    shown = value
  view:
    column:
      if shown:
        ${tag} value=note input=typed aria-label="Note" decorations=TextDecorations(value=note, spans=all ? layered : [mention])
      text note testId="out"
      button "Layer" press=layer
      button "Hide" press=show(false)
      button "Show" press=show(true)
`;

/** Build `contract`, open it, and pass the page and its field to \`run\`. */
async function open(contract,run,options={}){
  const dir=mkdtempSync(join(tmpdir(),'exact-decorations-'));
  let page;
  try{
    writeFileSync(join(dir,'app.json'),JSON.stringify({name:'Note',app:{name:'Note',id:'dev.exact.note'}}));
    writeFileSync(join(dir,'app.contract'),contract);
    const errors=[];
    page=await publishedPage(dir,join(dir,'site'),browser,options);
    page.on('pageerror',error=>errors.push(error.message));
    await run(page,page.getByLabel('Note'));
    expect(errors).toEqual([]);
  }finally{
    await page?.close();
    rmSync(dir,{recursive:true,force:true});
  }
}

/** Each painted run of the field: its text, and the declarations of the highlights over it. */
const painted=field=>field.evaluate(n=>{
  const rules={};
  for(const sheet of document.styleSheets)for(const rule of sheet.cssRules){
    const name=/^::highlight\((.*)\)$/.exec(rule.selectorText)?.[1];
    if(name)rules[name]=rule.style.cssText;
  }
  const runs=[];
  for(const [name,marks] of CSS.highlights)for(const mark of marks)
    if(mark.field===n)runs.push([mark.startOffset,mark.endOffset,rules[name]]);
  return runs.sort((a,b)=>a[0]-b[0]||a[1]-b[1]||(a[2]<b[2]?-1:1)).map(([from,to,css])=>[n.value.slice(from,to),css]);
});
const PINK='color: light-dark(rgb(213, 32, 82), rgb(255, 133, 173));';
const caret=field=>field.evaluate(n=>[n.selectionStart,n.selectionEnd]);

for(const [tag,options] of [['input'],['textarea'],['textarea',{routed:true}],['input',{dev:true}]].map(([tag,o={}])=>[tag,o])){
  test(`a ${tag} paints its ranges ${JSON.stringify(options)}`,()=>open(source(tag,options),async(page,field)=>{
    await until(async()=>(await painted(field)).length,'paint before the first gesture');
    expect(await painted(field)).toEqual([['@sam',PINK]]);
    await field.focus();
    await field.evaluate(n=>n.setSelectionRange(7,7));
    await page.keyboard.type('uel');
    expect(await field.inputValue()).toBe('hi @samuel 🌊');
    expect(await painted(field)).toEqual([['@samuel',PINK]]);
    expect(await caret(field)).toEqual([10,10]);

    // The app refuses this edit, so its state and its record stay as they were.
    await page.keyboard.type('!');
    expect(await field.inputValue()).toBe('hi @samuel 🌊');
    expect(await painted(field)).toEqual([['@samuel',PINK]]);
    expect(await caret(field)).toEqual([10,10]);

    await field.press('Home');
    await page.keyboard.type('o ');
    expect(await painted(field)).toEqual([['@samuel',PINK]]);
    await field.press('ControlOrMeta+z');
    expect(await field.inputValue()).toBe('hi @samuel 🌊');
    expect(await painted(field)).toEqual([['@samuel',PINK]]);
    expect(await page.getByTestId('out').textContent()).toBe('hi @samuel 🌊');
  },{flags:options.dev?['--dev']:[]}),30000);
}

test('a later span wins each colour, and lines add up',()=>open(source('input'),async(page,field)=>{
  await page.getByRole('button',{name:'Layer'}).click();
  const blue='rgb(0, 0, 255);';
  const expected=[
    ['hi ','color: rgb(34, 119, 153);'],
    ['hi @s','background-color: rgb(255, 238, 136);'],
    ['i','text-decoration-line: line-through;'],
    ['i','text-decoration-line: underline;'],
    ['@s',PINK],
    ['am 🌊','background-color: '+blue],
    ['am 🌊','color: '+blue],
    ['am 🌊','text-decoration-line: underline;'],
  ];
  expect(await painted(field)).toEqual(expected);
}),30000);

test('the ranges of a removed field go when another is painted',()=>open(source('input'),async(page,field)=>{
  const marks=()=>page.evaluate(()=>[...CSS.highlights.values()].reduce((n,marks)=>n+marks.size,0));
  await until(marks,'paint');
  for(const name of ['Hide','Show'])await page.getByRole('button',{name}).click();
  await field.waitFor();
  expect(await painted(field)).toEqual([['@sam',PINK]]);
  expect(await marks()).toBe(1);
}),30000);

test('a field on a page that a link opens is painted',()=>open(`routes nav:
  tab start "/"
  tab write "/write"

decoration mention color="#d52052"
component App:
  state note = "hi @sam"
  action typed(value: string):
    note = value
  view:
    column:
      link "Write" href="/write"
      if top(nav).name == "start":
        text "Start" testId="start"
      if top(nav).name == "write":
        textarea value=note input=typed aria-label="Note" decorations=TextDecorations(value=note, spans=[TextDecorationSpan(name="mention", start=3, end=7)])
`,async(page,field)=>{
  await page.getByRole('link',{name:'Write'}).click();
  await field.waitFor();
  await until(async()=>(await painted(field)).length,'paint');
  expect(await painted(field)).toEqual([['@sam','color: rgb(213, 32, 82);']]);
  await field.press('End');
  await page.keyboard.type('!');
  expect(await painted(field)).toEqual([['@sam','color: rgb(213, 32, 82);']]);
}),30000);

test('each row of a list paints its own field',()=>open(`decoration mention color="#d52052"
type Line = {id: number, text: string}
component App:
  state lines: Line[] = [Line(id=1, text="a @b"), Line(id=2, text="@cd"), Line(id=3, text="none")]
  action typed(id: number, value: string):
    lines = lines.map((line) => line.id == id ? Line(id=id, text=value) : line)
  action drop:
    lines = lines.slice(1)
  view:
    column:
      for line in lines key=line.id:
        input value=line.text input=typed(line.id) aria-label=\`Line \${line.id}\` decorations=TextDecorations(value=line.text, spans=[TextDecorationSpan(name="mention", start=line.text.indexOf("@") < 0 ? 99 : line.text.indexOf("@"), end=line.text.length)])
      button "Drop" press=drop
`,async page=>{
  const texts=async id=>(await painted(page.getByLabel('Line '+id))).map(([run])=>run);
  await until(async()=>(await texts(1)).length,'paint');
  expect(await Promise.all([1,2,3].map(texts))).toEqual([['@b'],['@cd'],[]]);
  await page.getByLabel('Line 3').press('End');
  await page.keyboard.type(' @x');
  await page.getByRole('button',{name:'Drop'}).click();
  expect(await Promise.all([2,3].map(texts))).toEqual([['@cd'],['@x']]);
}),30000);

test('a check names what a host cannot paint',()=>{
  const dir=mkdtempSync(join(tmpdir(),'exact-decorations-'));
  const check=(host,contract)=>{
    writeFileSync(join(dir,'app.contract'),contract);
    const {exitCode,stdout}=Bun.spawnSync([webPublisher(process.env.EXACT_BIN),'check',host,'--json'],{cwd:dir});
    return exitCode===0?'':stdout.toString();
  };
  try{
    writeFileSync(join(dir,'app.json'),JSON.stringify({name:'Note',app:{name:'Note',id:'dev.exact.note'}}));
    const [input,area]=['input','textarea'].map(tag=>source(tag));
    for(const host of ['web','android'])for(const field of [input,area])expect(check(host,field)).toBe('');
    expect(check('ios',area)).toBe('');
    expect(check('ios',input)).toMatch(/Use a `textarea`/);
    for(const host of ['macos','linux','windows'])expect(check(host,area)).toMatch(/Omit `decorations`|support `decorations`/);
    for(const host of ['web','android'])for(const [from,to,why] of [
      [' input=typed','',/`value` and an `input` handler/],
      ['color="#227799"','text-shadow="1px 1px #fff"',/text-shadow/],
      ['background-color="currentcolor" color="#0000ff"','background-color="currentcolor"',/explicit `color`/],
    ])expect(check(host,input.replace(from,to))).toMatch(why);
    expect(check('web',input.replace(' aria-label',' type="password" aria-label'))).toMatch(/`text`, `search`/);
  }finally{rmSync(dir,{recursive:true,force:true});}
},30000);

const small=({declares='decoration mention color="#d52052"',before='',record='value=note',spans='[TextDecorationSpan(name="mention", start=3, end=7)]'}={})=>`${declares}
component App:
  state note = "hi @sam"
  action typed(value: string):
    note = value
  action replace:
    note = "oh, @kim"
  view:
    column:
${before}
      input value=note input=typed aria-label="Note" decorations=TextDecorations(${record}, spans=${spans})
      button "Replace" press=replace
`;

test('a decoration takes the colours of the theme and of a profile',()=>open(small({declares:`theme:
  ink="light-dark(#112233, #ddeeff)"
color-profile --press src="assets/press.icc"
decoration mention color="ink" background-color="color(--press 1 0 0)"`}),async(page,field)=>{
  await until(async()=>(await painted(field)).length,'paint');
  expect((await painted(field)).at(-1)).toEqual(['@sam','color: light-dark(rgb(17, 34, 51), rgb(221, 238, 255));']);
  // Chromium does not draw profile colours, so read the rule itself.
  expect(await page.content()).toContain('{background-color:color(--press 1 0 0)}');
}),30000);

test('a page whose only colour pair is in a decoration follows the dark scheme',()=>open(small({declares:'decoration mention color="light-dark(#d52052, #ff85ad)"'}),async page=>{
  expect(await page.evaluate(()=>getComputedStyle(document.documentElement).colorScheme)).toBe('light dark');
}),30000);

test('a long page paints its field as it opens',()=>open(small({before:Array.from({length:80},(_,i)=>`      text "Line ${i}"`).join('\n')}),async(page,field)=>{
  await until(async()=>(await painted(field)).length,'paint before the first gesture');
  expect(await painted(field)).toEqual([['@sam','color: rgb(213, 32, 82);']]);
}),30000);

test('the ranges of a text that the app replaces are the ones it computed',()=>open(small({spans:'[TextDecorationSpan(name="mention", start=note.indexOf("@"), end=note.length)]'}),async(page,field)=>{
  await until(async()=>(await painted(field)).length,'paint');
  await page.getByRole('button',{name:'Replace'}).click();
  expect(await field.inputValue()).toBe('oh, @kim');
  expect((await painted(field)).map(([run])=>run)).toEqual(['@kim']);
}),30000);

test('a range keeps whole characters when a neighbour shares half of one',()=>open(small({record:'value="😎😀 hi"',spans:'[TextDecorationSpan(name="mention", start=2, end=4)]'}),async(page,field)=>{
  // Text at the start of a range joins it.
  for(const [text,run] of [['😎😀 hi','😀'],['😀 hi','😀'],['😎😎😀 hi','😎😀'],['x😎😀 hi','😀']]){
    await field.fill(text);
    expect((await painted(field)).map(([run])=>run)).toEqual([run]);
  }
}),30000);

// The cases of `kernel/schema/src/decorations.rs`.
test('ranges of an earlier text follow the change to the current one',()=>open(`decoration mention color="#d52052"
component App:
  state note = "😀@usera end"
  action typed(value: string):
    note = value
  view:
    input value=note input=typed aria-label="Note" decorations=TextDecorations(value="😀@usera end", spans=[TextDecorationSpan(name="mention", start=2, end=8)])
`,async(page,field)=>{
  for(const [text,run] of [['x😀@usera end','@usera'],['😀@usera end!','@usera'],['😀@usXera end','@usXera'],['😀@u end','@u'],['😀 end'],['']]){
    await field.fill(text);
    expect((await painted(field)).map(([run])=>run)).toEqual(run?[run]:[]);
  }
}),30000);

test('a composition keeps its text, its caret and the paint',()=>open(source('textarea'),async(page,field)=>{
  await until(async()=>(await painted(field)).length,'paint');
  await field.focus();
  await field.evaluate(n=>n.setSelectionRange(0,0));
  const input=await page.context().newCDPSession(page);
  const compose=text=>input.send('Input.imeSetComposition',{text,selectionStart:text.length,selectionEnd:text.length});
  await compose('に');
  await compose('にほ');
  expect(await field.inputValue()).toBe('にほhi @sam 🌊');
  expect(await painted(field)).toEqual([['@sam',PINK]]);
  expect(await caret(field)).toEqual([2,2]);
  await input.send('Input.insertText',{text:'日本'});
  expect(await field.inputValue()).toBe('日本hi @sam 🌊');
  expect(await page.getByTestId('out').textContent()).toBe('日本hi @sam 🌊');
  expect(await painted(field)).toEqual([['@sam',PINK]]);
}),30000);

test('a browser without ranges in fields shows an ordinary field',()=>open(source('input'),async(page,field)=>{
  await field.focus();
  await field.press('End');
  await page.keyboard.type('ok');
  expect(await page.getByTestId('out').textContent()).toBe('hi @sam 🌊ok');
  expect(await page.evaluate(()=>CSS.highlights.size)).toBe(0);
},{init:()=>{for(const kind of [HTMLInputElement,HTMLTextAreaElement])delete kind.prototype.createValueRange;}}),30000);
