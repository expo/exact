function persistRecord(text, target, value) {
  let at=0;
  function shape(depth=0) {
    if(depth>64) throw 0;
    const kind=text[at++];
    if('nbs'.includes(kind)&&kind) return [kind];
    if(kind==='?'||kind==='*') return [kind,shape(depth+1)];
    if(kind!=='{') throw 0;
    const fields=[];
    while(text[at]!=='}') {
      const start=at;
      while(text[at]&&!':,{}'.includes(text[at])) at++;
      if(at===start||text[at++]!==':') throw 0;
      const name=text.slice(start,at-1);
      if(fields.some(f=>f[0]===name)) throw 0;
      fields.push([name,shape(depth+1)]);
      if(text[at++]!==',') throw 0;
    }
    at++;
    return ['{',fields];
  }
  function reads(saved,current) {
    if(saved[0]!==current[0]) throw 0;
    if(saved[0]==='{') for(const [name,type,fallback] of current[1]) {
      const field=saved[1].find(f=>f[0]===name);
      if(field) reads(field[1],type);
      else if(fallback===undefined) throw 0;
    }
    if(saved[0]==='?'||saved[0]==='*') reads(saved[1],current[1]);
  }
  function read(saved,current,v) {
    switch(saved[0]) {
      case '{':
        if(!Array.isArray(v)||v.length!==saved[1].length) throw 0;
        return current[1].map(([name,type,fallback])=>{
          const i=saved[1].findIndex(f=>f[0]===name);
          return i<0?fallback:read(saved[1][i][1],type,v[i]);
        });
      case '?': return v===null?null:read(saved[1],current[1],v);
      case '*':
        if(!Array.isArray(v)) throw 0;
        return v.map(v=>read(saved[1],current[1],v));
      case 'n': if(!Number.isFinite(v)) throw 0; break;
      case 'b': if(typeof v!=='boolean') throw 0; break;
      case 's': if(typeof v!=='string') throw 0; break;
    }
    return v;
  }
  try {
    if(typeof text!=='string') return undefined;
    const saved=shape();
    if(at!==text.length) return undefined;
    read(saved,saved,value);
    reads(saved,target);
    return read(saved,target,value);
  } catch { return undefined; }
}
