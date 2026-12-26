let composingField=null;
addEventListener('compositionstart',e=>{composingField=e.target},true);
addEventListener('compositionend',()=>{composingField=null},true);
// Joins the call just before it.
function selectionThen(after){
  const call=browserCommands.at(-1);
  call[0]=answerSelection;
  call[1]=[call[1],after];
}
function answerSelection([call,after],key){
  let field,made,outcome='unavailable';
  const read=()=>[field.value,field.selectionStart,field.selectionEnd];
  focusById(call[1],key,node=>{
    if(node.selectionStart==null||node.matches(':disabled')||!node.getClientRects().length)return;
    if(composingField===node)outcome='composing';
    else{
      elementCommand(call,key);
      field=node;
      made=read();
    }
  });
  // The other commands of the turn run first, and one of them can change the field again.
  queueMicrotask(()=>{
    let range=[-1,-1];
    if(made&&r.contains(field)){
      const now=read();
      if(made.every((value,i)=>value===now[i])){
        outcome='selected';
        range=made.slice(1);
      }
    }
    turn(after(outcome,...range));
  });
}
