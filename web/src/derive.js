const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
/*groups{*/function shareFields(a,b,groups){
  if(a===b)return b;
  let same=a.length===b.length,out;
  for(let i=0;i<Math.min(a.length,b.length);i++){
    const x=a[i],y=b[i];
    if(Object.is(x,y))continue;
    const value=groups?shareFields(x,y,false):cacheEqual(x,y)?x:y;
    if(!Object.is(value,x))same=false;
    if(!Object.is(value,y))(out??=b.slice())[i]=value;
  }
  return same?a:out??b;
}
/*}else{*//*}groups*/function derived(key,inputs,compute/*group_arg{*/,groups/*}else{*//*}group_arg*//*steps{*/,run/*}else{*//*}steps*/){const old=deriveCache.get(key);/*scoped{*/scopeUse(key);/*}else{*//*}scoped*/if(old&&cacheEqual(old.inputs,inputs))/*steps{*/{
  if(run)run.steps=old.steps;
  old.inputs=inputs;
  return old.value;
}/*}else{*/return old.inputs=inputs,old.value;/*}steps*/const next=/*steps{*/run?run(compute):/*}else{*//*}steps*/compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,true):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(key,{inputs,value/*steps{*/,steps:run?.steps/*}else{*//*}steps*/});return value;}
