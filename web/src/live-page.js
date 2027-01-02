// What an open page hands to the next build of `exact dev`, and what it takes from the last one
// (LLP 1243.001 D7). A value keeps its name, its owner and its type, never its number in the plan.
const exactNeeds=/*needs*/;
{
  const slots=/*slots*/,answers=/*resources*/,replies=/*mutations*/,uses=/*uses*/,loops=/*loops*/;
  const first=read(),started=[];
  const same=(a,b)=>Object.is(a,b)||JSON.stringify(a)===JSON.stringify(b);
  const has=(list,row)=>row?list.findIndex(other=>other&&other[0]===row[0]&&other[1]===row[1]):-1;
  const asks=typeof resources==='undefined'?[]:resources,sends=typeof mutations==='undefined'?[]:mutations;
  for(const row of asks)started.push(row.value);
  // The view computes a late initial value. A late state of an instance has changed once it was written.
  const late=slots.flatMap((name,i)=>name?.[2]==='root'?[i]:[]),wrote=new Set();
  const changed=(slot,value,own)=>slots[slot][2]==='instance'?own:!same(value,first[slot]);
  const restored=r.exactHeld||typeof current==='undefined'?{}:current().kept??{};
  // The calls and loops around an instance, by name or by number.
  const path=(steps,use,loop)=>steps.map(([kind,key,...rest])=>{
    if(kind==='s'){const [step]=rest.length?path([rest],use,loop):[[]];return [kind,key,...step];}
    return kind==='u'?[kind,use(key)]:[loop(kind),key];
  });
  const named=steps=>path(steps,i=>uses[i],i=>loops[i]);
  const numbered=steps=>path(steps,name=>uses.indexOf(name),name=>{
    const at=Object.keys(loops).find(i=>loops[i]===name);return at===undefined?-1:+at;
  });
  const lost=steps=>steps.some(step=>step.some(part=>part===undefined||part===-1));
  const holdCells=()=>{
    if(typeof routeLocals==='undefined')return [];
    const cells=[];
    for(const [identity,cell]of routeLocals){
      // The mount of a timer has no value.
      if(cell.mutation!==undefined||!('value'in cell))continue;
      const [slot,steps]=JSON.parse(identity),place=named(steps);
      if(slots[slot]&&!lost(place)&&changed(slot,cell.value,cell.wrote))cells.push([slots[slot],place,cell.value]);
    }
    return cells;
  };
  const holdVisits=()=>typeof keptRows==='undefined'||typeof routeOwn==='undefined'?[]:Object.entries(keptRows).flatMap(([id,row])=>
    slots.flatMap((name,slot)=>name&&routeOwn[slot]in row&&changed(slot,row[routeOwn[slot]],id in restored||wrote.has(id+' '+slot))?[[id,name,row[routeOwn[slot]]]]:[]));
  const put=(held,cells,undo)=>{
    if(late.length&&typeof initialize==='function'){
      // As on a page load, before any answer.
      initialize();
      const now=read();
      for(const i of late)write(i,first[i]=now[i]);
    }
    for(const [name,value]of held.state){const i=has(slots,name);if(i>=0)write(i,value);}
    for(const [name,place,value]of held.cells){
      const slot=has(slots,name),steps=numbered(place);
      if(slot<0||lost(steps)||typeof routeLocals==='undefined')continue;
      const identity=JSON.stringify([slot,steps]);
      routeLocals.set(identity,{...routeLocals.get(identity),identity,value,wrote:true});cells.push(identity);
      if(typeof $bv!=='undefined')$bv[slot]++;
    }
    // The last answer stays on screen while the new build asks again.
    for(const [name,value,members]of held.answers){
      const row=asks[has(answers,name)];
      if(!row)continue;
      if(row.chunks){if(value?.chunks){
        // As after `refresh`, the loaded pages stay until the first page has answered.
        Object.assign(row,value,{views:new Map(),version:{},previous:null});forced.add(asks.indexOf(row));
      }continue;}
      if(!members){if(!row.entries)row.value=value;continue;}
      if(!row.entries)continue;
      const known=new Set(),last=new Map(members),{entries,initial}=row;
      let next=[];
      row.entries=()=>{
        const rows=entries();
        next=[...new Set(rows.map(([key])=>key))].filter(key=>!known.has(key));
        for(const key of next)known.add(key);
        return rows;
      };
      row.initial=()=>{const key=next.shift();return last.has(key)?last.get(key):initial();};
      undo.push(()=>Object.assign(asks[has(answers,name)],{entries,initial}));
    }
    for(const [name,value,failure]of held.replies){
      const row=sends[has(replies,name)];
      if(row)Object.assign(row,{value,failure},'failed'in row?{failed:!!failure}:{});
    }
  };
  // A history entry, which the body of the turn can load, also holds the states that nobody changed.
  const putVisits=held=>{
    if(typeof keptSet==='undefined')return;
    for(const id of Object.keys(keptRows))keptSet(id,[]);
    for(const [id,name,value]of held.visits){
      const slot=has(slots,name);
      if(slot<0||routeOwn[slot]===undefined)continue;
      const row=keptRows[id]?.slice()??[];row[routeOwn[slot]]=value;keptSet(id,row);wrote.add(id+' '+slot);
    }
    if(typeof $bv!=='undefined')for(const slot in routeOwn)$bv[slot]++;
  };
  r.exactLive={
    needs:exactNeeds,
    wrote(slot,key){
      if(typeof routeOwn!=='undefined'&&typeof routeDepth!=='undefined'&&routeOwn[slot]!==undefined)
        wrote.add(parseInt(JSON.parse(key)[routeDepth[slot]-1][1])+' '+slot);
      else if(typeof routeLocal!=='undefined')routeLocal(slot,key).wrote=true;
    },
    settle(){
      const now=read();
      for(const i of late)first[i]=now[i];
      r.exactLive.settle=null;
    },
    // A send belongs to the build that made it.
    busy:()=>sends.some(row=>row.pending||row.active?.length||row.waiting?.length),
    hold(){
      const now=read();
      return {
        state:slots.flatMap((name,i)=>name&&!same(now[i],first[i])?[[name,now[i]]]:[]),
        cells:holdCells(),
        visits:holdVisits(),
        answers:answers.flatMap((name,i)=>{
          const row=asks[i];
          if(!name||!row)return [];
          if(row.chunks){
            const {identity,generation,current,cursor,hasMore,capped,count,size}=row;
            return count?[[name,{identity,generation,committed:generation,current,cursor,hasMore,capped,count,size,chunks:row.chunks.slice(0,count)}]]:[];
          }
          if(!row.entries)return same(row.value,started[i])?[]:[[name,row.value]];
          const empty=row.initial();
          return [[name,null,asks.filter(m=>m.family===i&&!same(m.value,empty)).map(m=>[m.key,m.value])]];
        }),
        replies:replies.flatMap((name,i)=>{
          const row=sends[i];
          return name&&row&&(row.failure||row.value!=null)?[[name,row.value,row.failure]]:[];
        }),
      };
    },
    // Ends the modules and observers of the rows. The caller ends the rest.
    leave(keep=[]){hidden=true;try{patch(r,keep);}catch(error){console.error(error);}},
  };
  // The first turn that the page accepts takes the state over. `turn` calls `open` before its body
  // and `settle` once it has committed, so a turn that waits for a view tries again with the state.
  const held=r.exactHeld;
  if(held){
    delete r.exactHeld;
    const undo=[];
    let cells=[];
    const back=()=>{for(const run of undo.splice(0))run();};
    Object.assign(r.exactLive,{
      adopt:held.adopt,
      open(){back();cells=[];put(held,cells,undo);},
      visit(){putVisits(held);},
      settle(){
        back();
        // An instance that the new view does not show starts afresh when it appears.
        const live=identity=>typeof scopeRefs!=='undefined'?scopeRefs.has(identity):typeof routeSeen==='undefined'||(routeSeen.has?.(identity)??true);
        for(const identity of cells)if(!live(identity))routeLocals.delete(identity);
        r.exactLive.adopt=r.exactLive.open=r.exactLive.visit=r.exactLive.settle=null;
        r.exactLive.opened=true;
      },
    });
  }
}
