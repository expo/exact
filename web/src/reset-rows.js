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
/*}else{*//*}rows*//*fade{*/function $slideEdit(event){
  const {target:n,type}=event;
  if(type==='compositionstart'){
    delete n._resetInput;
    return;
  }
  if(type==='click'&&n.type!=='checkbox')return;
  // A discarded input can still commit through change or compositionend.
  const paired=n._resetInput===type||n._resetInput==='compositionend'&&event.isComposing;
  if(type!=='click')delete n._resetInput;
  if(!paired){
    if(!slideUpdate)return;
    const resets=slideResets;
    slideFlush();
    if(slideResets===resets)return;
  }
  event.stopImmediatePropagation();
  if(event.isComposing)n._resetInput='compositionend';
  else if(type==='input'&&(n.localName==='select'||n.type==='range'))n._resetInput='change';
  if(type==='compositionend'||event.isComposing){
    n.composing=n._eventComposing=false;
    n._composition=null;
    n._eventEnding=true;
  }
  const repair=()=>{
    if(!n.isConnected)return;
    if(n.model!==undefined&&typeof controlRepair==='function')controlRepair(n);
    else if(n.type==='checkbox')n.checked=n.defaultChecked;
    else if(n.localName==='select'){
      for(const option of n.options)option.selected=option.defaultSelected;
      if(!n.multiple&&n.selectedIndex<0)n.selectedIndex=0;
    }else if('defaultValue' in n)n.value=n.defaultValue;
  };
  /* Cancel the click before it produces input and change. The browser
     restores the previous check after the click returns. */
  if(event.type==='click'){
    event.preventDefault();
    setTimeout(repair,0);
  }else repair();
  if(type==='compositionend')n._heard=n.value;
}
/*}else{*//*}fade*/function $resetEnd(){
  /*fade{*/if($ended())slideResets++;
  /*}else{*//*}fade*/$didReset=false;
  $resetNext=nav.next;
  /*rows{*//*blur{*/$dropped=null;
/*}else{*//*}blur*//*}else{*//*}rows*/}
