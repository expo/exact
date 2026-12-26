const picks=r._picks=new Map();
picks.ears=new AbortController();
for(const type of ['input','change'])r.addEventListener(type,e=>{
  if(!e.isTrusted)return;
  const n=e.target,key=n.type==='checkbox'?'checked':'value';
  const types=(picks.get(n)?.types??new Set()).add(type);
  picks.delete(n);
  picks.set(n,{types,key,value:n[key]/*control.site*/});
},{signal:picks.ears.signal});
