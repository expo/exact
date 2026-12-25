const streamArguments={/*streams*/};
// The gates keep a ticket whose request reads the same. A stream needs a new one, because its
// answer never ends. A closed gate has no arguments and already shows no event.
function streamsMoved(){
  let moved=false;
  for(const id in streamArguments){
    const [none,context]=streamArguments[id],index=resources[id].members?.[0]??+id,row=resources[index],
      asked=/*inputs{*/JSON.stringify(row.identity)/*}else{*/row.signature/*}inputs*/;
    if(!row.enabled||row.streamAsked===asked)continue;
    // A change to a `with` value asks again about the same thing.
    const subject=/*inputs{*/JSON.stringify(row.identity?.slice(0,row.identity.length-context))/*}else{*/asked/*}inputs*/;
    if(row.active?.capability){
      row.active={resource:index,request:row.active.request,forced:true};
      row.pending=moved=true;
      row.failed=/*inputs{*/row.reread=/*}else{*//*}inputs*/false;
      row.failure=null;
    }
    if(row.streamAsked!==undefined&&row.streamSubject!==subject){
      row.value=none();
      moved=true;
    }
    row.streamAsked=asked;
    row.streamSubject=subject;
  }
  return moved;
}
