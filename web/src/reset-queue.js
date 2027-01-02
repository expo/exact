for(const [index,m] of mutations.entries()){
  // The resetting action may itself have queued a send.
  if(!m.waiting?.length||m.waiting[0].number>before)continue;
  /*blur{*/const {waiting,next,stalled}=m;
  $dropped?.undo.push(()=>Object.assign(m,{waiting,next,stalled}));
  /*}else{*//*}blur*/m.waiting=m.waiting.filter(entry=>entry.number>before);
  m.next=Infinity;
  m.stalled=null;
  /*refresh{*/reconcile(index);/*}else{*//*}refresh*/
}
