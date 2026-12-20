// Each framed instance's timers are rows of T after the root's, armed as theirs are.
// A row belongs to the local its instance owns first and goes when that local goes.
const clockRows=new Map();let clockStaged=null;T.push({at:Infinity,k:null});
function clockTask(own,id,d,repeat,frame,kv,dv,f){let t=clockRows.get(id);if(!t){let identity;for(const [key,value]of routeLocals)if(value===own){identity=key;break;}t={id,identity,d,repeat,frame,epoch:0,k:null,at:Infinity,armed:false};clockRows.set(id,t);}t.kv=kv;t.dv=dv;t.f=f;}
// Reading a gate here must not keep a local the committing view released.
function clockStage(){const seen=routeSeen,none={add(){},has(){return true}};routeSeen={add(){},locals:none,entries:none,children:new Map()};try{const staged=[];for(const t of clockRows.values()){if(!routeLocals.has(t.identity))continue;const k=t.kv(),key=k===null?null:JSON.stringify(k);staged.push([t,key,key!==null&&key!==t.k&&t.dv?clockDelay(t.dv()):null]);}return staged;}finally{routeSeen=seen;}}
function clockApply(staged){const n=c.now();for(const t of clockRows.values())if(!routeLocals.has(t.identity)){clockRows.delete(t.id);const i=T.indexOf(t);if(i>=0)T.splice(i,1);}for(const [t,key,d]of staged||[]){if(clockRows.get(t.id)!==t)continue;if(!t.armed){t.armed=true;T.push(t);}if(d!==null)t.d=d;if(key!==t.k){if(t.frame)t.epoch++;t.k=key;t.at=key===null?Infinity:n+t.d;}}}
