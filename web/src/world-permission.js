// Runs within the press that sent it, while Safari still lets the page ask. A canvas that leaves
// ends its question: nobody is left for the answer, and the game stops its own sensor.
function permissionStart(entry){
  const {capability,request:{permission:[,name]/*account{*/,gen/*}else{*//*}account*/}}=entry;/*account{*/
  if(gen!==accountGen)return;/*}else{*//*}account*/
  const answer=reply=>{/*account{*/if(gen===accountGen)/*}else{*//*}account*/complete(capability,reply)};
  askGame(name).then(value=>answer({value}),why=>answer({kind:'Refused',message:String(why?.message??why)}));
}
async function askGame(name){
  const state=[...gameHandles.values()].find(m=>m.name===name);
  if(!state?.ready)throw 'the game is not ready';
  state.left??=new Promise((_,end)=>{state.leave=end;});
  return Promise.race([state.handle.allowShake(),state.left]);
}
