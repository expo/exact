function coveredVisits(){
  const stack=nav.stack,out=/*tabs{*/nav.tabs.flatMap(([tab,rows])=>tab===nav.tab?[]:rows.map(v=>v[0]))/*}else{*/[]/*}tabs*/;
  /*asks{*/const asked=new Map([...r.querySelectorAll('[data-route-modal]')]/*leaving{*/.filter(n=>!isLeaving(n))/*}else{*//*}leaving*/.map(n=>[n.dataset.exactVisit,n.getAttribute('navigationpresentation')]));
  /*}else{*//*}asks*/const kinds=stack.map(([id,name],i)=>{
    /*asks{*/const own=asked.get(String(id));
    if(own)return own==='fullscreen'?own:'sheet';
    /*}else{*//*}asks*//*declared{*/const kind=i&&routeRows.find(row=>row.name===name)?.presentation;
    return kind==='modalOnCompact'?coveredCompact()&&'sheet':kind;/*}else{*/return 0;/*}declared*/
  });
  /*split{*/const fold=routeSplitFold(),{cols}=routeSplitColumns(stack,routeSplitWidth(),fold),last=cols.at(-1);
  const folded=fold&&last>=2;
  /*}else{*//*}split*/const pushed=new Set(),hidden=[];
  let full=false;
  for(let i=stack.length;i--;){
    const group=kinds.findLastIndex((kind,at)=>kind&&at<=i),place=group<0?/*split{*/cols[i]/*}else{*/0/*}split*/:'m'+group;
    if(full||pushed.has(place)/*split{*/||folded&&place===0/*}else{*//*}split*/)hidden.push(stack[i][0]);
    if(kinds[i]==='fullscreen')full=true;
    else if(!kinds[i])pushed.add(place);
  }
  return out.concat(hidden.reverse());
}
const coveredEqual=(a,b)=>a.length===b.length&&a.every((id,i)=>id===b[i]);
function coverVisits(){
  let next;
  /*late{*/if(nav!==published){
    const visits=value=>/*tabs{*/value.tabs.flatMap(tab=>tab[1])/*}else{*/value.stack/*}tabs*/.map(v=>v[0]),open=published?visits(published):[];
    next=visits(nav).filter(id=>!open.includes(id)||$covered.includes(id));
  }else /*}else{*//*}late*/next=coveredVisits();
  if(!coveredEqual(next,$covered))$covered=next;
}
let coverTried;
function coverCheck(){
  const next=coveredVisits(),key=String(next);
  if(coveredEqual(next,$covered))coverTried=undefined;
  else if(!hidden&&key!==coverTried){
    coverTried=key;
    queueMicrotask(()=>turn(()=>{}));
  }
}
/*compact{*/const coveredCompact=()=>/*split{*/routeSplitWidth()<600/*}else{*/coverMedia.matches/*}split*/;
/*split{*//*}else{*/const coverMedia=matchMedia('(max-width:599px)');coverMedia.addEventListener('change',coverCheck);/*}split*//*}else{*//*}compact*/
