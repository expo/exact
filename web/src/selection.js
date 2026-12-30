// Field selections live on the control. Reader selections live on the document.
function attachSelection(n,type,run){
  if(n._styled||n.matches('textarea,input')){
    const deliver=e=>{
      /*formats{*/if(type==='select'&&n.hasAttribute('data-exact-editor')){
        const s=editorFacts(n);
        if(s)run({target:n,selection:[s.formats,s.mixed,s.link,s.unavailable,s.atom],stopPropagation(){}});
      }else /*}else{*//*}formats*/run(/*range{*/type==='selectionchange'?Object.assign(e,{range:textRange(n)}):/*}else{*//*}range*/e);
    };
    n.addEventListener(type,deliver);
    /*formats{*/if(type==='select'&&n.hasAttribute('data-exact-editor')){
      for(const k of ['selectionchange','focus'])n.addEventListener(k,deliver);
    }/*}else{*//*}formats*/
    return;
  }
  n.setAttribute('data-exact-selection','');
  n._readSelection=run;/*source{*/
  if(n.hasAttribute('data-markdown-source'))return;/*}else{*//*}source*/
  // Hand off the final range after a drag. Selection changes during it
  // would replace the reader with an editor before the user lets go.
  let press;
  n.addEventListener('pointerdown',e=>{
    press=null;
    if(n.dataset.markdownSourceSelection!=='true'||!e.isPrimary||e.button||e.target.closest('a[href]'))return;
    const touch=e.pointerType==='touch';
    press={touch,blocked:touch&&readerDrag(n),source:n._markdown,x:e.clientX,y:e.clientY};
  });
  for(const type of ['pointercancel','contextmenu'])n.addEventListener(type,()=>{if(press)press.blocked=true});
  n.addEventListener('click',e=>{
    const down=press;
    press=null;
    if(!down||n.dataset.markdownSourceSelection!=='true'||!e.detail||e.button||
       e.altKey||e.ctrlKey||e.metaKey||e.shiftKey||e.defaultPrevented||e.target.closest('a[href]'))return;
    let range=readerDrag(n);
    if(down.blocked||down.source!==n._markdown||(down.touch&&range))return e.stopPropagation();
    if(!range||Math.hypot(e.clientX-down.x,e.clientY-down.y)<=3){
      /*hosted{*/const root=n.getRootNode();
      /*}else{*//*}hosted*/const pos=document.caretPositionFromPoint?.(e.clientX,e.clientY/*hosted{*/,{shadowRoots:root.host?[root]:[]}/*}else{*//*}hosted*/);
      if(pos){
        range=document.createRange();
        range.setStart(pos.offsetNode,pos.offset);range.collapse(true);
      }else range=document.caretRangeFromPoint?.(e.clientX,e.clientY);
      if(!range)return;
    }
    if(!range.collapsed)e.stopPropagation();
    if(!n.contains(range.startContainer)||!n.contains(range.endContainer))return;
    const selection=readerSelection(n,range,true);
    if(!selection)return;
    e.stopPropagation();
    run({target:n,selection,stopPropagation(){}});
  });
}
/*hosted{*/// Chromium reports a selection in a field of a shadow tree to the document alone.
let fieldReports=false;
r.addEventListener('selectionchange',e=>{fieldReports||=e.isTrusted;},true);
/*}else{*//*}hosted*/document.addEventListener('selectionchange',e=>{
  if(e.target!==document)return;
  /*hosted{*/if(r.getRootNode().host){
    const field=document.activeElement;
    if(!fieldReports&&r.contains(field)&&field.matches('input,textarea'))
      field.dispatchEvent(new Event('selectionchange',{bubbles:true}));
  }
  /*}else{*//*}hosted*/const range=selectedRange();
  for(const node of r.querySelectorAll('[data-exact-selection]')){
    if(node.dataset.markdownSourceSelection==='true')continue;
    let value=['',0,0,[]];
    if(range?.intersectsNode(node)){
      const local=range.cloneRange();
      if(!node.contains(local.startContainer))local.setStart(node,0);
      if(!node.contains(local.endContainer))local.setEnd(node,node.childNodes.length);
      value=/*source{*/node.hasAttribute('data-markdown-source')?
        sourceSelection(node,local)??value:/*}else{*//*}source*/readerSelection(node,local,false);
    }else if(!node._selected)continue;/*source{*/
    if(node.hasAttribute('data-markdown-source')){
      if(!node._selected&&value[1]===value[2])continue;
      watchSource(node,value[1]!==value[2]?range:null);
    }/*}else{*//*}source*/
    node._selected=value[1]!==value[2];
    node._readSelection({target:node,selection:value,stopPropagation(){}});
  }
});

function selectedRange(){
  const sel=document.getSelection();/*hosted{*/
  const root=r.getRootNode();
  // `getRangeAt` reports the tree's host in place of the selected text.
  const [part]=root.host&&sel?.getComposedRanges?.({shadowRoots:[root]})||[];
  if(part){
    const range=document.createRange();
    range.setStart(part.startContainer,part.startOffset);
    range.setEnd(part.endContainer,part.endOffset);
    return range;
  }/*}else{*//*}hosted*/
  return sel?.rangeCount?sel.getRangeAt(0):null;
}

function readerDrag(node){
  const range=selectedRange();
  if(range&&!range.collapsed&&range.intersectsNode(node))return range;
}
