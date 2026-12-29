// A browser can finish two concurrent clipboard writes in either order, so each write of the page
// waits for the one before it.
let copying=null/*login{*/,copyingGen/*}else{*//*}login*/;
function copyPlace(){
  /*login{*/// A new login does not wait for a write of the previous one.
  if(copyingGen!==accountGen){copyingGen=accountGen;copying=null;}
  /*}else{*//*}login*/const ready=copying;
  let end;
  const mine=copying=new Promise(done=>{end=()=>{if(copying===mine)copying=null;done();};});
  return {ready,end};
}
// With no write before it, a copy starts at once, because Safari takes it only inside the press.
function copyNext(write){
  /*login{*/const gen=accountGen;
  /*}else{*//*}login*/const {ready,end}=copyPlace();
  const start=()=>Promise.resolve(/*login{*/gen!==accountGen?null:/*}else{*//*}login*/write()).finally(end);
  ready?ready.then(start):start();
}
/*commands{*/function copyCommand(call){copyNext(()=>moduleCommand(call));}
/*}else{*//*}commands*//*sends{*/// A send starts by itself, after the commands of its action. This command keeps its place among them.
function copySent(){
  const entry=mutations.flatMap(m=>m.active).sort((a,b)=>a.number-b.number)
    .find(e=>e.capability&&!e.copy&&copyWrites.includes(e.request.appSource));
  if(entry)entry.copy=copyPlace();
}
// A send that waited in a queue takes its place when it starts.
function copyTurn(entry){
  if(copyWrites.includes(entry.request.appSource))return (entry.copy??=copyPlace()).ready;
}
/*}else{*//*}sends*/
