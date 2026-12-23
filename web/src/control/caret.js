let caretResize;
function watchCaret(n){
  if(typeof ResizeObserver!=='function')return;
  caretResize??=new ResizeObserver(entries=>{for(const {target} of entries)keepCaret(target);});
  const start=()=>{n._caret=caretView(n);caretResize.observe(n);};
  n.addEventListener('focus',start);
  n.addEventListener('blur',()=>{caretResize.unobserve(n);n._caret=null;});
  n.addEventListener('scroll',()=>{
    const seen=n._caret;
    if(!seen)return;
    if(seen.width===n.clientWidth&&seen.height===n.clientHeight)n._caret=caretView(n);
    else if(n.scrollTop+n.clientHeight<n.scrollHeight-1)n._caret=null;
  });
  if(n===n.getRootNode().activeElement)start();
}
function caretView(n){
  const mirror=document.createElement('div'),style=getComputedStyle(n),{clientWidth:width,clientHeight:height}=n;
  for(const name of ['fontFamily','fontSize','fontStyle','fontWeight','lineHeight','letterSpacing','wordSpacing','tabSize','direction','textAlign','textIndent','textTransform','whiteSpace','wordBreak','overflowWrap','padding'])mirror.style[name]=style[name];
  Object.assign(mirror.style,{position:'fixed',visibility:'hidden',display:'block',boxSizing:'border-box',width:width+'px',left:0,top:0});
  return {mirror,width,height,top:n.scrollTop};
}
function caretLine(n,{mirror}){
  const at=n.selectionDirection==='backward'?n.selectionStart:n.selectionEnd,rest=document.createElement('span');
  rest.textContent=n.value.slice(at)+'\u200b';
  mirror.replaceChildren(n.value.slice(0,at),rest);
  r.append(mirror);
  const line=rest.getClientRects()[0],box=mirror.getBoundingClientRect(),scale=box.height/mirror.offsetHeight;
  mirror.remove();
  return line&&[(line.top-box.top)/scale,line.height/scale];
}
function keepCaret(n){
  if(!n.isConnected)caretResize.unobserve(n);
  if(!n.clientHeight)return;
  const seen=n._caret,view=caretView(n);
  if(seen&&(seen.width!==view.width||seen.height!==view.height)&&n.scrollHeight>view.height){
    const old=caretLine(n,seen),middle=old&&old[0]+old[1]/2-seen.top;
    if(middle>=0&&middle<seen.height){
      const [line,size]=caretLine(n,view);
      n.scrollTop=Math.min(line,Math.max(n.scrollTop,line+size-view.height));
    }
  }
  view.top=n.scrollTop;
  n._caret=view;
}
