// Whether `line-clamp` or `text-overflow` cuts a text. No event tells, so the page reads each
// listening text in the frame after a box, a word, a style or a font has changed.
const cutTexts=new Map();
let cutFrame=0;
function readCuts(){
  cutFrame=0;
  for(const [node,text] of cutTexts){
    if(!r.contains(node))continue;
    const style=getComputedStyle(node),clamp=style.webkitLineClamp!=='none';
    // Letters can reach out of a low line, but a hidden line adds its whole height.
    const line=parseFloat(style.lineHeight)||parseFloat(style.fontSize);
    const cut=clamp&&node.scrollHeight-node.clientHeight>line/2||
      (clamp||style.textOverflow!=='clip')&&node.scrollWidth>node.clientWidth;
    if(cut===text.cut)continue;
    text.cut=cut;
    text.run({target:node,truncated:cut,stopPropagation(){}});
  }
}
const cutLater=()=>{if(cutTexts.size)cutFrame||=requestAnimationFrame(readCuts);};
const cutBoxes=new ResizeObserver(cutLater);
new MutationObserver(cutLater).observe(document.documentElement,{subtree:true,childList:true,characterData:true,attributes:true});
document.fonts?.addEventListener('loadingdone',cutLater);
function observeCut(node,run){
  cutTexts.set(node,{run});
  cutBoxes.observe(node);
}
function retireCut(node){
  if(cutTexts.delete(node))cutBoxes.unobserve(node);
}
