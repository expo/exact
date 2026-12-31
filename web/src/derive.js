const deriveCache=/*journal{*/cacheTrack(new Map())/*}else{*/new Map()/*}journal*/;
/*groups{*/function shareFields(a,b,depth){
  if(a===b)return b;
  let end=a.length,j=b.length,same=end===j,out;
  if(!same)while(end&&j&&cacheEqual(a[end-1],b[j-1])){
    end--;
    j--;
    if(a[end]!==b[j])(out??=b.slice())[j]=a[end];
  }
  for(let i=0;i<Math.min(end,j);i++){
    const x=a[i],y=b[i];
    if(Object.is(x,y))continue;
    const rows=depth===2||depth===1&&Array.isArray(x)&&Array.isArray(y)&&Array.isArray(y[0]);
    const value=rows?shareFields(x,y,depth-1):cacheEqual(x,y)?x:y;
    if(!Object.is(value,x)){
      // An unchanged prefix of fresh records is what each child would compare again.
      if(!depth&&!out)return b;
      same=false;
    }
    if(!Object.is(value,y))(out??=b.slice())[i]=value;
  }
  return same?a:out??b;
}
/*}else{*//*}groups*/function derived(key,inputs,compute/*group_arg{*/,groups/*}else{*//*}group_arg*//*steps{*/,run/*}else{*//*}steps*/){const old=deriveCache.get(key);/*scoped{*/scopeUse(key);/*}else{*//*}scoped*/if(old&&cacheEqual(old.inputs,inputs))/*steps{*/{
  if(run)run.steps=old.steps;
  old.inputs=inputs;
  return old.value;
}/*}else{*/return old.inputs=inputs,old.value;/*}steps*/const next=/*steps{*/run?run(compute):/*}else{*//*}steps*/compute(),value=/*groups{*/groups&&old?shareFields(old.value,next,2):/*}else{*//*}groups*/old&&cacheEqual(old.value,next)?old.value:next;deriveCache.set(key,{inputs,value/*steps{*/,steps:run?.steps/*}else{*//*}steps*/});return value;}
