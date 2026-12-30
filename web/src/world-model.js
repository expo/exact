function modelStart(entry){
  const {capability,request:{model,args/*account{*/,gen/*}else{*//*}account*/}}=entry;/*account{*/
  if(gen!==accountGen)return;/*}else{*//*}account*/
  const answer=reply=>{/*account{*/if(gen===accountGen)/*}else{*//*}account*/complete(capability,reply)};
  moveModel(model,args).then(value=>answer({value}),why=>answer({kind:'Refused',message:String(why?.message??why).replace(/^Error: /,'')}));
}
function moveModel(model,[name,place,url]){
  return askGame(name,async(handle,state)=>{
    // A later request ends the download of an earlier one, whose file could arrive last.
    const turn=new AbortController(),turns=state.models??=new Map();
    turns.get(place)?.abort('another load or an unload took this place before the model was on the device');
    turns.set(place,turn);
    try{
      if(model==='@unloadModel'){
        await handle.unloadModel(place);
        return false;
      }
      const file=await fetch(url,{signal:turn.signal});
      if(!file.ok)throw `the model's file answered ${file.status}`;
      const upload=await file.arrayBuffer();
      turn.signal.throwIfAborted();
      await handle.loadModel(place,upload);
      return true;
    }catch(why){
      // WebKit rejects with an AbortError, whatever the reason of the abort.
      throw turn.signal.aborted?turn.signal.reason:why;
    }finally{
      if(turns.get(place)===turn)turns.delete(place);
    }
  });
}
