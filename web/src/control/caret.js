let caretResize;
function watchCaret(n){
  if(typeof ResizeObserver!=='function')return;
  caretResize??=new ResizeObserver(entries=>{for(const {target} of entries)keepCaret(target);});
  n.addEventListener('focus',()=>caretResize.observe(n));
  n.addEventListener('blur',()=>{caretResize.unobserve(n);n._caret=null;});
  n.addEventListener('scroll',()=>{
    const seen=n._caret;
    if(!seen)return;
    if(seen.width===n.clientWidth&&seen.height===n.clientHeight)n._caret=caretView(n);
    else if(n.scrollTop+n.clientHeight<n.scrollHeight-1)seen.top=n.scrollTop;
  });
  if(n===n.getRootNode().activeElement)caretResize.observe(n);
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
  const {top,height}=rest.getClientRects()[0],y=top-mirror.getBoundingClientRect().top;
  mirror.remove();
  return [y,height];
}
function keepCaret(n){
  if(!n.clientHeight)return;
  const seen=n._caret,view=caretView(n);
  if(seen&&n.scrollHeight>n.clientHeight){
    const [y,height]=caretLine(n,seen),middle=y+height/2-seen.top;
    if(middle>=0&&middle<seen.height){
      const [line,size]=caretLine(n,view);
      n.scrollTop=Math.min(line-1,Math.max(n.scrollTop,line+size+1-n.clientHeight));
    }
  }
  view.top=n.scrollTop;
  n._caret=view;
}
