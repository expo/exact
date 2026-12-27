{
// A text that wraps takes the largest size that fits its box, in steps of 1/64 px, down to its limit.
// The rule is that of `leaf/fit.rs` in the layout engine.
const root=/*root*/null,known=new Map(),own=new WeakMap(),sizes=new ResizeObserver(rows=>{
  const changed=new Set(rows.map(row=>row.target));
  refit([...known.keys()].filter(text=>(changed.has(text)||changed.has(holder(text)))&&moved(text)));
});
// Forgets the changes that this script makes. A page that never changes has no need of it.
let settle=()=>{};
// A text at the top of a shadow tree has no parent element.
const holder=text=>text.parentElement??text;
// What the size depends on: the box, and what the text inherits.
function room(text){
  const {width,height}=getComputedStyle(text),around=getComputedStyle(holder(text));
  return [width,height,around.width,around.height,around.font,around.letterSpacing,around.whiteSpace,limit(around)].join();
}
const limit=style=>style.getPropertyValue('--exact-text-fit');
const moved=text=>text.isConnected&&room(text)!==known.get(text);
// Writes a style, or without a value restores what the page wrote last.
function write(node,name,value){
  const all=own.get(node)??{},last=all[name],now=node.style[name],page=last&&last.ours===now?last.page:now;
  node.style[name]=value??page;
  all[name]={page,ours:node.style[name]};
  own.set(node,all);
}
function fit(text){
  const parts=[text,...text.querySelectorAll('*')];
  for(const part of parts)write(part,'fontSize');
  write(text,'textFit');
  const style=getComputedStyle(text),{width,padding}=style,share=parseFloat(limit(style));
  if(!(share<100&&parseFloat(width)>=0)||style.whiteSpace==='nowrap')return;
  // The browser would shrink a word that is too wide below the limit.
  write(text,'textFit','none');
  const points=parts.map(part=>parseFloat(getComputedStyle(part).fontSize));
  const pixels=size=>Math.min(points[0],size/64);
  // Three copies out of the flow, so that measuring moves nothing: the lines that a `line-clamp`
  // leaves, all the lines, and the longest word.
  const copies=['','display:block;-webkit-line-clamp:none;','display:block;-webkit-line-clamp:none;width:min-content;'].map(more=>{
    const copy=text.cloneNode(true);
    copy.removeAttribute('id');
    copy.style.cssText+=`;position:absolute;inset:auto;visibility:hidden;transition:none;animation:none;padding:${padding};`+
      `width:${width};height:auto;min-width:0;max-width:none;min-height:0;max-height:none;`+more;
    return copy;
  });
  text.after(...copies);
  const copied=copies.map(copy=>[copy,...copy.querySelectorAll('*')]);
  const [shown,all,word]=copies.map(copy=>getComputedStyle(copy));
  const over=(length,room)=>parseFloat(length)>parseFloat(room)+.02;
  const fits=(size,height)=>{
    for(const nodes of copied)nodes.forEach((node,i)=>node.style.fontSize=points[i]*pixels(size)/points[0]+'px');
    return !(style.overflowWrap==='normal'&&over(word.width,width)||over(all.height,shown.height)||over(all.height,height));
  };
  const step=points=>Math.ceil(points*64-.01),least=step(points[0]*share/100),most=step(points[0]);
  const largest=(size,height)=>{
    if(least>=size||fits(size,height))return size;
    let best=least;
    if(fits(best,height))while(size-best>1){
      const middle=(size+best)>>1;
      if(fits(middle,height))best=middle;else size=middle;
    }
    return best;
  };
  const draw=size=>{
    if(size<most)parts.forEach((part,i)=>write(part,'fontSize',points[i]*pixels(size)/points[0]+'px'));
    return size;
  };
  // The parent sizes the box by the text that fits its width. Then the height of the box counts.
  draw(largest(draw(largest(most,'Infinity')),style.height));
  for(const copy of copies)copy.remove();
}
function refit(texts){
  if(!texts.length)return;
  // Sizes that this changes are observed again in the next frame, after the browser has delivered these.
  sizes.disconnect();
  for(const text of texts)if(text.isConnected)fit(text);
  for(const text of texts)if(text.isConnected)known.set(text,room(text));
  settle();
  requestAnimationFrame(observe);
}
function observe(){
  for(const text of known.keys())if(text.isConnected){
    sizes.observe(text);
    sizes.observe(holder(text));
  }else known.delete(text);
}
function find(){
  const added=[...root.querySelectorAll('[data-exact-text-fit]')].filter(text=>!known.has(text));
  for(const text of added)known.set(text,'');
  refit(added);
}
function change(rows){
  const texts=new Set();
  for(const {type,target} of rows){
    const text=(target.closest?target:target.parentElement)?.closest('[data-exact-text-fit]');
    if(known.has(text))texts.add(text);
    else if(type==='attributes')for(const text of known.keys())if(target.contains(text)&&moved(text))texts.add(text);
  }
  refit([...texts]);
  if(rows.some(row=>row.type==='childList'))find();
}
const again=()=>refit([...known.keys()]);
document.fonts.addEventListener('loadingdone',again);
/*added*/
find();
}
