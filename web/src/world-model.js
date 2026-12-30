function modelStart(entry){
  const {capability,request:{model,args/*account{*/,gen/*}else{*//*}account*/}}=entry;/*account{*/
  if(gen!==accountGen)return;/*}else{*//*}account*/
  const answer=reply=>{/*account{*/if(gen===accountGen)/*}else{*//*}account*/complete(capability,reply)};
  moveModel(model,args).then(value=>answer({value}),why=>answer({kind:'Refused',message:String(why?.message??why).replace(/^Error: /,'')}));
}
function moveModel(model,[name,place,url]){
  return askGame(name,async(handle,state)=>{
    // A slower file must not take the place from a later request.
    const turn={},turns=state.models??=new Map();
    turns.set(place,turn);
    if(model==='@unloadModel'){
      await handle.unloadModel(place);
      return false;
    }
    const file=await fetch(url);
    if(!file.ok)throw `the model's file answered ${file.status}`;
    const upload=await file.arrayBuffer();
    if(turns.get(place)!==turn)throw 'another load or an unload took this place before the model was on the device';
    await handle.loadModel(place,upload);
    return true;
  });
}
