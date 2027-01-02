// A field can take back the `reset` of the turn around it, and then a visit from before it is still
// there.
let $didReset=false,$resetNext=0/*rows{*//*blur{*/,$dropped=null/*}else{*//*}blur*//*}else{*//*}rows*/;
const $ended=()=>$didReset&&!(nav.tabs?.flatMap(([,stack])=>stack)??nav.stack).some(([id])=>id<$resetNext);
/*rows{*/// The answers in this tab can be the last person's, so each resource starts again.
function $resetRows(/*snapshot{*/saved/*}else{*//*}snapshot*/){
  if($ended()){
    /*blur{*/// The turn around this one has done it.
    if($dropped)return;
    $dropped=/*undo{*/{undo:[],resources:saved.resources}/*}else{*/saved.resources/*}undo*/;
    /*}else{*//*}blur*/$dropRows(/*queues{*/saved.sequence/*}else{*//*}queues*/);
  }/*blur{*/else if($dropped){
    /*undo{*/for(const restore of $dropped.undo)restore();
    if($dropped.resources)/*}else{*//*}undo*/resources.splice(0,resources.length,...$dropped/*undo{*/.resources/*}else{*//*}undo*/.map(/*copy*/));
    /*pages{*/for(const row of resources)if(row.pageLimit)pageRestore(row);
    /*}else{*//*}pages*/$dropped=null;
  }/*}else{*//*}blur*/
}
/*}else{*//*}rows*/function $resetEnd(){
  /*fade{*/if($ended())slideResets++;
  /*}else{*//*}fade*/$didReset=false;
  $resetNext=nav.next;
  /*rows{*//*blur{*/$dropped=null;
/*}else{*//*}blur*//*}else{*//*}rows*/}
