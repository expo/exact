const ears=new AbortController(),picks=r._picks=new Map(),held=picks.held=new Map();
picks.site=k=>/^n?(/*control.sites*/)(?!\d)/.exec(k)?.[1];
picks.end=()=>{ears.abort();r._picks=null;};
const put=(n,p)=>{picks.delete(n);picks.set(n,p);};
const text=(n,input,change)=>{
  const t=held.get(n)??{n},p=picks.get(n)??{t};
  if(input||n.value!==t.value)p.input=1;
  p.change=change;
  t.value=p.value=n.value;
  held.set(n,t);
  put(n,p);
};
for(const type of ['input','change'])r.addEventListener(type,e=>{
  if(!e.isTrusted)return;
  const n=e.target,at=picks.site(n.dataset.k??n.dataset.x);
  if(!at)return text(n,type==='input',type==='change');
  const p=picks.get(n)??{at,site:picks.site};
  p[type]=picks.wake=1;
  p.value=n[p.key=n.type==='checkbox'?'checked':'value'];
  held.set(n,p);
  put(n,p);
},{signal:ears.signal});
