// Take the box before a replacement can move it. Only the copy outlives the row.
function playExits(parent,rows){
  const reduced=matchMedia('(prefers-reduced-motion: reduce)');
  const keep=new Set(rows.map(row=>row.key));
  for(const [node,animation] of parent._exits){
    if(keep.has(node.dataset.k))continue;
    parent._exits.delete(node);
    if(reduced.matches)continue;
    const {left,top,width,height}=node.getBoundingClientRect();
    if(!width||!height)continue;
    const copy=node.cloneNode(true),css=getComputedStyle(node);
    copy.inert=true;
    copy.setAttribute('aria-hidden','true');
    for(const element of [copy,...copy.querySelectorAll('*')]){
      for(const attr of element.getAttributeNames()){
        if(attr.startsWith('data-')||['id','name','form','autofocus'].includes(attr))element.removeAttribute(attr);
      }
    }
    Object.assign(copy.style,{
      position:'fixed',margin:0,inset:'auto',left:left+'px',top:top+'px',
      boxSizing:'border-box',width:width+'px',height:height+'px',
      font:css.font,color:css.color,direction:css.direction,pointerEvents:'none',
      transition:'none',animation
    });
    document.documentElement.append(copy);
    function retire(){
      copy.remove();
      reduced.removeEventListener('change',retire);
      removeEventListener('pagehide',retire);
    }
    reduced.addEventListener('change',retire);
    addEventListener('pagehide',retire);
    Promise.allSettled(copy.getAnimations().map(a=>a.finished)).then(retire);
  }
}
