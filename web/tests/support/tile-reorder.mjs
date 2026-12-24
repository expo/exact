import { beforeAll, describe, test, expect } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

// Inputs name the slots at rest, even after the app changes the order.
async function slots(page) {
  const grid = page.locator('#tiles');
  const grip = page.getByTestId('b').locator('[data-reorderfor][tabindex="0"]');
  await grip.waitFor();
  const read = () => grid.evaluate(async list => {
    await new Promise(requestAnimationFrame);
    const centre = el => {
      const {x,y,width,height} = el.getBoundingClientRect();
      return [x+width/2,y+height/2];
    };
    const cells = fn => Object.fromEntries([...list.children].map(el=>[el.dataset.testid,centre(fn(el))]));
    return {at:cells(el=>el), grips:cells(el=>el.querySelector('button')),
      scrolled:{page:scrollY,grid:list.scrollTop}, sent:list.getRootNode().querySelector('[data-testid=drops]').textContent};
  });
  const {at:slots,grips} = await read(), rest = Object.values(slots);
  async function see(order,{drops='',lift,scroll}={}) {
    const end = performance.now()+2000;
    for (;;) {
      const {at,sent,scrolled} = await read(), dy = scroll ? at.a[1]-slots.a[1] : 0;
      const diff = sent===drops ? {} : {drops:{expected:drops,sent}};
      if (scroll && !(Math.abs(scrolled[scroll.target]-scroll.limit)<1))
        diff.scroll = {...scroll,actual:scrolled[scroll.target]};
      for (const [i,tile] of [...order].entries()) {
        const target = tile==='b' && lift ? lift.map((n,j)=>n+slots.b[j]) : [rest[i][0],rest[i][1]+dy];
        if (!at[tile]?.every((n,j)=>Math.abs(n-target[j])<0.5)) diff[tile] = {at:at[tile],target};
      }
      if (!Object.keys(diff).length || performance.now()>end) return expect(diff).toEqual({});
    }
  }
  const cdp = await page.context().newCDPSession(page);
  const point = type => (slot,dx=0,dy=0) => cdp.send('Input.dispatchMouseEvent',{
    type, x:grips[slot][0]+dx, y:grips[slot][1]+dy, button:'left',
    buttons:type==='mouseReleased'?0:1, ...(type==='mouseWheel' && {deltaX:0,deltaY:80}),
  });
  return {page,grid,grips,grip,see,key:k=>page.keyboard.press(k),
    down:point('mousePressed'),move:point('mouseMoved'),up:point('mouseReleased'),wheel:point('mouseWheel')};
}

export function registerTileReorder(build, visit) {
  for (const host of ['published','dev','embed']) describe('mounted tiles · '+host, () => {
    const dev = host==='dev', embed = host==='embed';
    const layout = dev ? 'virtualized=false display="grid" grid-template-columns="100px 100px 100px"' :
      'display="flex" flex-direction="row" flex-wrap="wrap"';
    const source = `component App:
  state tiles = ["a", "b", "c", "d", "e"${dev ? '' : ', "f"'}]
  state drops = ""
  action move(item: string, before: string?):
    let rest = tiles.filter(k => k != item)
    let i = match before { case some(b) => rest.indexOf(b), case none => rest.length }
    tiles = rest.slice(0, i).concat([item]).concat(rest.slice(i, rest.length))
    drops = drops + item + "/" + (match before { case some(b) => b, case none => "end" }) + ","
  view:
    column:
      list id="tiles" width=316 ${layout} gap=8 reorderdrop=move:
        for tile in tiles key=tile:
          column width=100 height=100 testId=tile:
            button "Move" reorderFor="tiles" touch-action="none" aria-label=tile
      text drops testId="drops"
`;
    const tail = dev ? '' : 'f', original = 'abcde'+tail;
    let html, answer;
    beforeAll(()=>{
      const {out,result} = build('tile-order-'+host,source,dev,{},embed);
      expect(result.exitCode,result.stdout.toString()+result.stderr.toString()).toBe(0);
      const files = new Set(JSON.parse(result.stdout).result.files.map(f=>'/'+f.file));
      answer = path=>path==='/' ? undefined : files.has(path) ?
        new Response(Bun.file(join(out,path))) : new Response(null,{status:404});
      html = embed ? '<input aria-label="Outside the grid" autofocus><div id="host"></div><script type="module">import {mount} from "/index.js"; mount(document.getElementById("host"))</script>' :
        readFileSync(join(out,'index.html'),'utf8');
    }, 30000);
    function scenario(name,run,{css,animated=false}={}) {
      test(name,()=>visit(html,async (page,url)=>{
        if (!animated) await page.emulateMedia({reducedMotion:'reduce'});
        await page.goto(url.href);
        if (css) await page.locator('#tiles').evaluate((el,css)=>{
          const root = el.getRootNode(), sheet = new CSSStyleSheet();
          sheet.replaceSync(css);
          root.adoptedStyleSheets = [...root.adoptedStyleSheets,sheet];
        },css);
        await run(await slots(page));
      },answer), 15000);
    }

    for (const mode of embed ? ['wheel'] : ['page','zoom:1.25','scale:.5','scale:1.25']) {
      const scrollPage = mode==='page';
      const css = scrollPage ? 'body{min-height:200vh}' :
        '#tiles{margin:50px;height:'+(dev?126:128)+'px;overflow:auto;'+(embed?'':mode)+'}';
      scenario('hold, scroll and cancel · '+mode, async ({page,grid,grips,down,move,up,wheel,key,see}) => {
        const limit = scrollPage ? 80 : await grid.evaluate(el=>el.scrollHeight-el.clientHeight);
        const scroll = {target:scrollPage?'page':'grid',limit};
        expect(limit).toBeGreaterThan(0);
        const dy = scrollPage || embed ? 32 : await grid.evaluate(el=>el.getBoundingClientRect().bottom)-2-grips.b[1];
        await down('b');
        await move('b',0,dy);
        if (embed) await wheel('b',0,dy);
        if (scrollPage) await page.evaluate(()=>scrollTo(0,80));
        await see('acdeb'+tail,{lift:[0,dy],scroll});
        expect(await page.getByTestId('b').evaluate(async el=>{
          await new Promise(requestAnimationFrame);
          let afterScroll = 0;
          el.getBoundingClientRect = ()=>{afterScroll++;return Element.prototype.getBoundingClientRect.call(el);};
          await new Promise(requestAnimationFrame);
          delete el.getBoundingClientRect;
          return afterScroll;
        })).toBe(0);
        await key('Escape');
        await up('b',0,dy);
        await see(original,{scroll});
      }, {css});
    }
    if (embed) return;

    scenario('hold the slot through the midpoint band', async ({down,move,up,see}) => {
      await down('b');
      await move('c');
      await see('acbde'+tail);
      await move('b',50);
      await see('acbde'+tail,{lift:[50,0]});
      await move('b',48);
      await see(original,{lift:[48,0]});
      await up('b',48);
      await see(original);
    });
    for (const scale of [1,0.5]) {
      scenario('make room across rows at '+scale*100+'%', async ({down,move,up,see}) => {
        await down('b');
        await move('d');
        await see('acdbe'+tail);
        await up('d');
        await see('acdbe'+tail,{drops:'b/e,'});
      }, {animated:true, css:'body{scale:'+scale+';transform-origin:0 0}'});
    }
    scenario('count travel through the release', async ({down,move,up,see}) => {
      await down('b');
      await move('d');
      await see('acdbe'+tail);
      await up('a');
      await see('bacde'+tail,{drops:'b/a,'});
      await down('a');
      await up('a',7);
      await see('bacde'+tail,{drops:'b/a,'});
      await down('a');
      await up('b');
      await see(original,{drops:'b/a,b/c,'});
    });
    for (const css of ['','#tiles{width:317px} #tiles>*{flex-grow:1} [data-testid=b]{margin-top:.1px}']) {
      scenario('reach the last slot by key'+(css?' with one spare pixel':''), async ({grip,key,see}) => {
        await grip.press('Space');
        for (const [step,order] of [['Right','acbde'+tail],['Left',original],['Down','acdeb'+tail],
            ['Up',original],['Down','acdeb'+tail],['Right','acde'+tail+'b']]) {
          await key('Arrow'+step);
          await see(order);
        }
        await key('Enter');
        await see('acde'+tail+'b',{drops:'b/end,'});
      }, {css});
    }
  });
}
