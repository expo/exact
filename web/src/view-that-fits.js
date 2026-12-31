{
// A box shows the first of its children that fits its width, or else the last one. Its own natural
// width is that of the first child, so its width never depends on the choice.
const root=/*root*/null,name='data-exact-view-that-fits',shown='data-exact-fits',apart='dialog,[popover]',known=new Map(),
  sizes=new ResizeObserver(()=>refit([...known.keys()].filter(moved),requestAnimationFrame));
// Forgets the changes that this script makes. A page that never changes has no need of it.
let settle=()=>{};
const px=value=>parseFloat(value)||0;
function width(box){
  const style=getComputedStyle(box);
  return px(style.width)-(style.boxSizing==='border-box'?
    px(style.paddingLeft)+px(style.paddingRight)+px(style.borderLeftWidth)+px(style.borderRightWidth):0);
}
// What the choice depends on besides the contents: the width of the box and of the window, and the
// font that the versions inherit.
function around(box){
  if(!box.getClientRects().length)return '';
  const {fontFamily,fontSize,fontWeight,fontStyle,fontStretch,letterSpacing,wordSpacing}=getComputedStyle(box);
  return [width(box),innerWidth,fontFamily,fontSize,fontWeight,fontStyle,fontStretch,letterSpacing,wordSpacing].join();
}
const moved=box=>box.isConnected&&around(box)!==known.get(box);
const depth=box=>{let n=0;while(box=box.parentElement)n++;return n;};
function choose(box,at){
  box.versions.forEach((version,i)=>version.toggleAttribute(shown,i===at));
  box.at=at;
}
// Lays the boxes out no more often than they are nested, however many there are.
function fit(boxes){
  const levels=[];
  for(const box of boxes)(levels[depth(box)]??=[]).push({box});
  // A box in a version that is not on screen gets its boxes when the box around it measures. One
  // that is hidden for another reason has none.
  const order=levels.filter(Boolean).map(level=>{
    level=level.filter(({box})=>box.getClientRects().length);
    for(const {box} of level)box.setAttribute(name,'measure');
    return level;
  }).reverse();
  // The width of a box inside a version counts for that version.
  for(const level of order){
    for(const item of level){
      item.versions=[...item.box.children].filter(version=>!version.matches(apart)&&getComputedStyle(version).display!=='none');
      item.widths=getComputedStyle(item.box).gridTemplateColumns.split(' ').map(px);
    }
    for(const {box,widths} of level)box.style.containIntrinsicInlineSize=(widths[0]??0)+'px';
  }
  for(const level of order.reverse()){
    for(const item of level)choose(item,0);
    for(const {box} of level)box.setAttribute(name,'chosen');
    // A choice can add or remove a scrollbar. A box then only goes on to a later version, so that
    // it cannot alternate between two.
    for(let more=true;more;){
      const next=level.map(({box,widths,versions,at})=>{
        const room=width(box)+.02,first=widths.findIndex(natural=>natural<=room);
        return Math.max(at,Math.min(first<0?1e9:first,versions.length-1));
      });
      more=false;
      level.forEach((item,i)=>{
        if(next[i]>item.at){
          choose(item,next[i]);
          more=true;
        }
      });
    }
  }
}
function refit(boxes,observing=now=>now()){
  // A choice can show or hide the boxes inside the versions, so they choose with it.
  const changed=new Set(boxes);
  boxes=[...known.keys()].filter(box=>box.isConnected&&(changed.has(box)||boxes.some(outer=>outer.contains(box))));
  if(!boxes.length)return;
  // The browser reports an error for a size that changes while it delivers sizes, so those are observed
  // again in the next frame.
  sizes.disconnect();
  fit(boxes);
  for(const box of boxes)known.set(box,around(box));
  settle();
  observing(observe);
}
function observe(){
  for(const box of known.keys())if(box.isConnected)sizes.observe(box);
  else known.delete(box);
  if(known.size)sizes.observe(document.documentElement);
}
function find(){
  const added=[...root.querySelectorAll(`[${name}]`)].filter(box=>!known.has(box));
  for(const box of added)known.set(box,'');
  refit(added);
}
function change(rows){
  const boxes=new Set();
  for(const {type,target} of rows)for(const box of known.keys()){
    if(box.contains(target)||type==='attributes'&&target.contains(box)&&moved(box))boxes.add(box);
  }
  refit([...boxes]);
  if(rows.some(row=>row.type==='childList'))find();
}
const all=()=>refit([...known.keys()]);
// WebKit can resolve ready without sending loadingdone.
const loading=()=>document.fonts.ready.then(all);
document.fonts.addEventListener('loading',loading);
if(document.fonts.status==='loading')loading();
// The natural size of an image is known when it has loaded.
const loaded=({target})=>refit([...known.keys()].filter(box=>box.contains(target)));
root.addEventListener('load',loaded,true);
/*added*/
find();
}
