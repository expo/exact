function deliverPicks(batch=r._picks??[]){
  r._picks?.end();
  for(const [n,p] of batch){
    p.t?.run?.(p);
    if(p.at)for(const type of ['input','change'])if(p[type]&&n['on'+type]&&r.contains(n)/*control.same*/){
      n[p.key]=p.value;
      n.dispatchEvent(new Event(type,{bubbles:true}));
    }
  }
}
