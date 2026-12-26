function deliverPicks(refused){
  const picks=r._picks;
  r._picks=null;
  picks.ears.abort();
  /*control.site*/
  for(const [n,p] of picks){
    if(p.run)p.run();
    else if(!refused&&n._control===1&&r.contains(n)/*control.same*/){
      n[p.key]=p.value;
      for(const type of p.types)n.dispatchEvent(new Event(type,{bubbles:true}));
    }
  }
}
