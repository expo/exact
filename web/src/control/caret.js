let caretResize;
function watchCaret(n){
  if(typeof ResizeObserver!=='function')return;
  caretResize??=new ResizeObserver(entries=>{for(const {target} of entries)keepCaret(target);});
  const start=()=>{n._caret=caretView(n);caretResize.observe(n);};
  n.addEventListener('focus',start);
  n.addEventListener('blur',()=>{caretResize.unobserve(n);n._caret=null;});
  // The browser can scroll while rewrapping. Only trust a scroll at the same size.
  n.addEventListener('scroll',()=>{
    const seen=n._caret;
    if(seen&&seen.width===n.clientWidth&&seen.height===n.clientHeight)n._caret=caretView(n);
  });
  if(n===n.getRootNode().activeElement)start();
}
function caretView(n){
  const mirror=document.createElement('div'),style=getComputedStyle(n),{clientWidth:width,clientHeight:height}=n;
  for(const name of ['fontFamily','fontSize','fontStyle','fontWeight','lineHeight','letterSpacing','wordSpacing','tabSize','direction','textAlign','textIndent','textTransform','whiteSpace','wordBreak','overflowWrap','padding'])mirror.style[name]=style[name];
  Object.assign(mirror.style,{position:'fixed',visibility:'hidden',display:'block',boxSizing:'border-box',border:0,margin:0,width:width+'px',left:0,top:0});
  return {mirror,width,height,top:n.scrollTop};
}
function caretLine(n,{mirror}){
  const at=n.selectionDirection==='backward'?n.selectionStart:n.selectionEnd,rest=document.createElement('span');
  // Text after the next hard break cannot move this line. The rest of its own paragraph can: a word wraps as a whole.
  const value=n.value,lf=mirror.style.whiteSpace==='pre-wrap'?value.indexOf('\n',at):-1;
  // A blank line before the marker keeps WebKit's first rect on the same line.
  rest.textContent=(lf<0?value.slice(at):value.slice(at,lf)+'\n\n')+'\u200b';
  mirror.replaceChildren(value.slice(0,at),rest);
  r.append(mirror);
  const line=rest.getClientRects()[0],box=mirror.getBoundingClientRect(),scale=box.height/mirror.offsetHeight;
  mirror.remove();
  return line&&[(line.top-box.top)/scale,line.height/scale];
}
function keepCaret(n){
  if(!n.isConnected){caretResize.unobserve(n);n._caret=null;}
  if(!n.clientHeight)return;
  const seen=n._caret,view=caretView(n);
  if(seen&&!n.readOnly&&(seen.mirror.style.cssText!==view.mirror.style.cssText||seen.height!==view.height)&&n.scrollHeight>view.height){
    const old=caretLine(n,seen),middle=old&&old[0]+old[1]/2-seen.top;
    const line=middle>=0&&middle<seen.height&&caretLine(n,view);
    if(line)n.scrollTo({top:Math.min(line[0],Math.max(n.scrollTop,line[0]+line[1]-view.height)),behavior:'instant'});
  }
  view.top=n.scrollTop;
  n._caret=view;
}
