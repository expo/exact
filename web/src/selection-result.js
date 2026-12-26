const composing=new WeakSet();
r.addEventListener('compositionstart',e=>composing.add(e.target),true);
// A field that leaves the page gets no `compositionend`. Its next composition starts with a focus.
for(const type of ['compositionend','focus'])r.addEventListener(type,e=>composing.delete(e.target),true);
// Joins the call just before it.
function selectionThen(after){
  const call=browserCommands.at(-1);
  call[0]=answerSelection;
  call[1]=[call[1],after];
}
// The field with its text and selection, or the outcome of a call that cannot select in it.
function readSelection(id,key){
  let held='unavailable';
  focusById(id,key,node=>{
    // A modal dialog makes the rest of the page inert without an attribute.
    const dialogs=[...r.querySelectorAll('dialog:modal')];
    if(node.selectionStart==null||node.matches(':disabled')||!node.checkVisibility({visibilityProperty:true})||dialogs.length&&!dialogs.some(dialog=>dialog.contains(node)))return;
    held=composing.has(node)&&node.matches(':focus')?'composing':[node,node.value,node.selectionStart,node.selectionEnd];
  });
  return held;
}
function answerSelection([call,after],key){
  const refused=held=>typeof held==='string';
  let held=readSelection(call[1],key);
  if(!refused(held)){
    elementCommand(call,key);
    held=readSelection(call[1],key);
  }
  // The other commands of the turn run first, and one of them can change the field again.
  queueMicrotask(()=>{
    const now=refused(held)?held:readSelection(call[1],key);
    const kept=!refused(now)&&now.every((value,i)=>value===held[i]);
    turn(after(kept?'selected':refused(now)?now:'unavailable',...(kept?now.slice(2):[-1,-1])));
  });
}
