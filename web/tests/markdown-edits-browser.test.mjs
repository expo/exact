// Drags and deletions in a styled Markdown field, and selections of its tables.
import {afterAll, expect, test} from 'bun:test';
import {mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';
import {site} from './adoption/sites.mjs';

const cli=webPublisher(process.env.EXACT_WEB_PUBLISHER);
const engines=['chromium',...(process.platform==='darwin'?['webkit','firefox']:[])];
const open={};
afterAll(()=>Promise.all(Object.values(open).map(async browser=>(await browser).close())));

/** Publishes `source` and runs `drive` on its page, which must raise no error. */
async function withPage(engine,source,drive){
  const app=mkdtempSync(join(tmpdir(),'exact-edits-')),out=join(app,'site');
  let server,context;
  try{
    writeFileSync(join(app,'app.json'),JSON.stringify({name:'Notes',app:{name:'Notes',id:'dev.exact.notes'},
      data:['markdown-tables'],web_live_markdown:true,web_styled_markdown:true}));
    writeFileSync(join(app,'app.contract'),source);
    const built=Bun.spawnSync([cli,'--static-web','build',app,'--out',out,'--json']);
    expect(built.exitCode,built.stdout.toString().slice(0,1200)).toBe(0);
    server=site(out);
    context=await (await (open[engine]??=suiteBrowser(engine))).newContext();
    const page=await context.newPage(),errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.setDefaultTimeout(5000);
    await page.goto(server.url);
    await drive(page);
    expect(errors).toEqual([]);
  }finally{
    await context?.close();
    server?.close();
    rmSync(app,{recursive:true,force:true});
  }
}
const put=(field,value,start,end=start)=>field.evaluate((n,[value,start,end])=>{
  n.focus();n.value=value;n.setSelectionRange(start,end);
  n.dispatchEvent(new InputEvent('input',{bubbles:true}));
},[value,start,end]);
const state=field=>field.evaluate(n=>[n.value,n.selectionStart,n.selectionEnd]);

const notes=`component App:
  state shown = false
  state body = "a"
  state picked = ""
  state proposals = ""
  state refuses = false
  action show:
    shown = true
  action pick(s: Selection):
    picked = s.text
  action refuse:
    refuses = true
  action propose(e: InputEvent):
    proposals = proposals + " " + e.inputType
    if refuses && e.inputType == "insertFromDrop":
      preventDefault()
  view:
    column width=400:
      button "Edit" press=show
      button "Refuse" press=refuse
      if shown:
        textarea aria-label="Draft" markup="markdown" bind=body beforeinput=propose
        textarea aria-label="Other" value=""
      text body testId="table" markup="markdown" data-markdown-tables="true" user-select="text" selectionchange=pick
      text picked testId="picked"
      text proposals testId="proposals"
`;
async function editor(page){
  await page.getByRole('button',{name:'Edit'}).click();
  const field=page.getByLabel('Draft');
  await put(field,'- ready',0);
  await field.locator('[data-exact-line=bullet]').waitFor();
  return field;
}

test.each(engines)('%s: a drag moves the source of the selection in one edit, and a refused one keeps it',engine=>
  withPage(engine,notes,async page=>{
    const field=await editor(page);
    // The middle of the first box of the character at `i`, or its left edge.
    const point=(i,edge)=>field.evaluate((n,[i,edge])=>{
      const box=n.createValueRange(i,i+1).getClientRects()[0];
      return [box.left+(edge?.5:box.width/2),box.top+box.height/2];
    },[i,edge]);
    async function drag(value,start,end,to){
      await put(field,value,start,end);
      const from=await point(start+1),target=typeof to==='number'?await point(to,true):to;
      await page.mouse.move(...from);
      await page.mouse.down();
      await page.mouse.move(from[0]+8,from[1]+2,{steps:3});
      await page.mouse.move(...target,{steps:5});
      await page.mouse.up();
    }
    for(const [value,start,end,to,after] of [
      ['one two\nthree four\nfive',0,3,14,[' two\nthree onefour\nfive',11,14]],
      ['one two\nthree four\nfive',14,18,4,['one fourtwo\nthree \nfive',4,8]],
      // The hidden syntax goes with its label.
      ['**one** two\n- three\n\nfive',2,5,21,[' two\n- three\n\n**one**five',14,21]],
      // Half of a label leaves the other half formatted.
      ['ab **cdef** gh\n\nend',7,14,16,['ab **cd**\n\nef ghend',11,16]],
      // A selection dropped on itself stays.
      ['one two\nthree',0,7,4,['one two\nthree',0,7]],
    ]){
      await drag(value,start,end,to);
      const label=JSON.stringify([value,start,to]);
      if(after[0]!==value){
        expect(await state(field),label).toEqual(after);
        await page.keyboard.press('ControlOrMeta+z');
        expect(await state(field),label+' undone').toEqual([value,start,end]);
      }else expect((await state(field))[0],label).toBe(value);
    }
    expect(await page.getByTestId('proposals').textContent()).toStartWith(' deleteByDrag insertFromDrop');
    // Another field takes the text in the browser's own way.
    const box=await page.getByLabel('Other').boundingBox();
    await drag('one two\nthree',0,3,[box.x+9,box.y+9]);
    expect(await page.getByLabel('Other').inputValue()).toBe('one');
    expect((await state(field))[0]).toBe(' two\nthree');
    await page.getByRole('button',{name:'Refuse'}).evaluate(n=>n.click());
    await drag('one two\nthree',0,3,10);
    expect((await state(field))[0]).toBe('one two\nthree');
  }),30000);

test.each(engines)('%s: a deletion without a direction takes its own range and joins no lines',engine=>
  withPage(engine,notes,async page=>{
    const field=await editor(page);
    const remove=(type,range)=>field.evaluate((n,[type,range])=>{
      const event=new InputEvent('beforeinput',{bubbles:true,cancelable:true,inputType:type});
      // Not every browser constructs an event of every type.
      Object.defineProperty(event,'inputType',{value:type});
      Object.defineProperty(event,'getTargetRanges',{value:()=>range?[n.createValueRange(...range)]:[]});
      return !n.dispatchEvent(event);
    },[type,range]);
    for(const type of ['deleteByDrag','deleteEntireSoftLine']){
      await put(field,'one\ntwo',3);
      expect(await remove(type)).toBe(true);
      expect(await state(field)).toEqual(['one\ntwo',3,3]);
    }
    expect(await remove('deleteEntireSoftLine',[0,3])).toBe(true);
    expect(await state(field)).toEqual(['\ntwo',0,0]);
    expect(await remove('deleteEntireSoftLine',[0,0])).toBe(true);
    expect((await state(field))[0]).toBe('\ntwo');
  }),30000);

test.each(engines)('%s: a selection across a table reads as its copied text',engine=>
  withPage(engine,notes,async page=>{
    const field=await editor(page),table=page.getByTestId('table');
    await put(field,'Before\n\n| a one | b |\n|---|---|\n| c | **d** x |\n| e | f |\nafter it\n\nlast',0);
    await table.locator('td').first().waitFor();
    for(const [from,i,to,j,text] of [
      ['a one',2,'b',1,'one\tb'],
      ['a one',2,'d',1,'one\tb\nc\td'],
      ['b',0,'f',1,'b\nc\td x\ne\tf'],
      ['e',0,'after',3,'e\tf\naft'],
      ['Before',3,'a one',3,'ore\na o'],
      ['a one',0,'a one',3,'a o'],
      ['b',0,'last',2,'b\nc\td x\ne\tf\nafter it\n\nla'],
    ])for(const backward of [false,true]){
      const own=await table.evaluate((n,[from,i,to,j,backward])=>{
        const texts=document.createTreeWalker(n,NodeFilter.SHOW_TEXT),found=[];
        while(texts.nextNode())found.push(texts.currentNode);
        const at=start=>found.find(node=>node.data.startsWith(start));
        const points=[at(from),i,at(to),j];
        getSelection().setBaseAndExtent(...(backward?[...points.slice(2),...points.slice(0,2)]:points));
        return getSelection().toString();
      },[from,i,to,j,backward]);
      expect(own).toBe(text);
      await page.waitForFunction(text=>document.querySelector('[data-testid=picked]').textContent===text,text);
    }
  }),30000);
