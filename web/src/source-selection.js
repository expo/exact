// A replacement can leave both DOM endpoints untouched. Never apply the old
// selection to the replacement, even when only a hidden destination changed.
function clearSource(node){
  if(!node._sourceRange)return;
  const mounted=node.isConnected&&r.contains(node);
  if(mounted&&readerDrag(node)===node._sourceRange)document.getSelection().removeAllRanges();
  watchSource(node,null);
  node._selected=false;
  if(mounted)node._readSelection({target:node,selection:['',0,0,[]],stopPropagation(){}});
}

function watchSource(node,range){
  node._sourceRange=range;
  if(!range){
    node._sourceObserver?.disconnect();
    node._sourceObserver=null;
    return;
  }
  if(node._sourceObserver)return;
  const observer=node._sourceObserver=new MutationObserver(changes=>{
    if(!node.isConnected||!r.contains(node)||changes.some(change=>node.contains(change.target)))
      clearSource(node);
  });
  // Watch the path for removal, and the paragraphs for text and reader
  // changes. A card's visible label can change independently of its source.
  for(let parent=node.parentElement;parent;parent=parent.parentElement)
    observer.observe(parent,{childList:true});
  const attributeFilter=['data-markdown-source','data-exact-source-ranges'];
  observer.observe(node,{attributeFilter,childList:true});
  for(const part of node.children)observer.observe(part,part.hasAttribute('data-markdown-source')?
    {attributeFilter}:{attributeFilter,childList:true,characterData:true,subtree:true});
}

function sourceSelection(node,range){
  if(range.collapsed)return;
  const source=node.dataset.markdownSource;
  let start,end,next=0;
  // Match each piece at its exact position. Only line breaks may be
  // outside the pieces, so repeated labels never decide an offset.
  for(const [index,part] of Array.from(node.children).entries()){
    const block=part.dataset.markdownSource;
    const fixed=block===undefined&&part.firstElementChild?.dataset.exactSourceRanges;
    const [text,ranges]=fixed?JSON.parse(fixed):[block??part._markdown??part.textContent,part._ranges];
    const at=source.indexOf(text,next);
    if(at<0||!/^[\r\n]*$/.test(source.slice(next,at)))return;
    const limit=at+text.length;
    const begins=part.contains(range.startContainer),ends=part.contains(range.endContainer);
    if(begins||ends){
      if(block!==undefined){
        if(begins)start=at;
        if(ends)end=limit;
      }else{
        if(!ranges&&part.textContent!==text)return;
        if(fixed){
          if(ranges.reduce((n,[length])=>n+length,0)!==part.textContent.length)return;
          part._ranges=ranges;
        }
        const local=range.cloneRange();
        if(!begins)local.setStart(part,0);
        if(!ends)local.setEnd(part,part.childNodes.length);
        const selection=readerSelection(part,local,true);
        if(!selection)return;
        if(begins)start=at+selection[1];
        if(ends)end=at+selection[2];
      }
    }
    if(range.startContainer===node&&range.startOffset===index)start=at;
    if(range.endContainer===node&&range.endOffset===index+1)end=limit;
    next=limit;
  }
  if(!/^[\r\n]*$/.test(source.slice(next))||!(start<end))return;
  const rects=Array.from(range.getClientRects(),b=>[b.x,b.y,b.width,b.height,false,false]);
  return [source.slice(start,end),start,end,rects];
}
