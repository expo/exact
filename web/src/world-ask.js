async function askGame(name/*models{*/,ask=handle=>handle.allowShake()/*}else{*//*}models*/){
  const state=[...gameHandles.values()].find(m=>m.name===name);
  if(!state?.ready)throw 'the game is not ready';
  state.left??=new Promise((_,end)=>{state.leave=end;});
  return Promise.race([/*models{*/ask(state.handle,state)/*}else{*/state.handle.allowShake()/*}models*/,state.left]);
}
