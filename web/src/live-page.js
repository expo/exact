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
      if(cell.mutation!==undefined)continue;
      const [slot,steps]=JSON.parse(identity),place=named(steps);
      if(slots[slot]&&!lost(place)&&!same(cell.value,first[slot]))cells.push([slots[slot],place,cell.value]);
    }
    return cells;
  };
  const holdVisits=()=>typeof keptRows==='undefined'||typeof routeOwn==='undefined'?[]:Object.entries(keptRows).flatMap(([id,row])=>
    slots.flatMap((name,slot)=>name&&routeOwn[slot]in row&&!same(row[routeOwn[slot]],first[slot])?[[id,name,row[routeOwn[slot]]]]:[]));
  const put=(held,cells,undo)=>{
    for(const [name,value]of held.state){const i=has(slots,name);if(i>=0)write(i,value);}
    for(const [name,place,value]of held.cells){
      const slot=has(slots,name),steps=numbered(place);
      if(slot<0||lost(steps)||typeof routeLocals==='undefined')continue;
      const identity=JSON.stringify([slot,steps]);
      routeLocals.set(identity,{...routeLocals.get(identity),value});cells.push(identity);
      if(typeof $bv!=='undefined')$bv[slot]++;
    }
    for(const [id,name,value]of held.visits){
      const slot=has(slots,name);
      if(slot<0||typeof keptSet==='undefined'||routeOwn[slot]===undefined)continue;
      const row=(keptRows[id]??[]).slice();row[routeOwn[slot]]=value;keptSet(id,row);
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
  r.exactLive={
    needs:exactNeeds,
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
    leave(){hidden=true;try{patch(r,[]);}catch(error){console.error(error);}},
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
      open(){back();cells=[];put(held,cells,undo);},
      settle(){
        back();
        // An instance that the new view does not show starts afresh when it appears.
        const live=identity=>typeof scopeRefs!=='undefined'?scopeRefs.has(identity):typeof routeSeen==='undefined'||(routeSeen.has?.(identity)??true);
        for(const identity of cells)if(!live(identity))routeLocals.delete(identity);
        r.exactLive.open=r.exactLive.settle=null;
        r.exactLive.opened=true;
      },
    });
  }
}
