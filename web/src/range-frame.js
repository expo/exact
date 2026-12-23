function rangeFrame(id,start,end,key){
  return focusById(id,key,node=>{
    if(node.selectionStart==null||node.type==='password'||!node.getClientRects().length||
       start<0||end<start||end>node.value.length)return;
    let rect;
    if(node.createValueRange){
      rect=node.createValueRange(start,end).getBoundingClientRect();
    }else{
      // A textarea's value is outside the document tree. Measure its UTF-16
      // offsets in a temporary text node without changing focus or selection.
      const mirror=document.createElement('div'),box=node.getBoundingClientRect();
      const style=getComputedStyle(node),s=mirror.style;
      for(const property of ['fontFamily','fontSize','fontStyle','fontWeight','lineHeight','letterSpacing','wordSpacing','tabSize','direction','textAlign','textIndent','textTransform','whiteSpace','overflowWrap','padding'])
        s[property]=style[property];
      Object.assign(s,{position:'fixed',visibility:'hidden',display:'block',boxSizing:'border-box',
        width:node.clientWidth+'px',left:box.x+node.clientLeft-node.scrollLeft+'px',top:box.y+node.clientTop-node.scrollTop+'px'});
      mirror.textContent=node.value+'\u200b';
      document.body.append(mirror);
      try{
        const range=document.createRange();
        range.setStart(mirror.firstChild,start);
        range.setEnd(mirror.firstChild,end);
        rect=range.getBoundingClientRect();
      }finally{mirror.remove()}
    }
    return [rect.x,rect.y,rect.width,rect.height,!node.createValueRange,false];
  })??[0,0,0,0,false,true];
}
