let slideUpdate,slideAnimation;
const slideMotion=matchMedia('(prefers-reduced-motion: reduce)');
function slideCancel(){
  /*shared{*/sharedShow?.();
  /*}else{*//*}shared*/slideUpdate=null;
  slideAnimation?.skipTransition();
}
function slideFlush(){
  if(slideUpdate){
    slideAnimation?.skipTransition();
    /*shared{*/sharedDrop();
    /*}else{*//*}shared*/slideUpdate();
  }
}
navigation.addEventListener('navigate',event=>{
  if(!slideUpdate||slideUpdate.arrival||event.navigationType!=='traverse'||!event.destination.sameDocument)return;
  const index=historyEntry().index,delta=event.destination.index-index;
  slideFlush();
  if(event.signal.aborted&&delta<0&&historyEntry().index>index)history.go(delta);
},true);
addEventListener('pagehide',event=>{
  if(event.persisted&&slideUpdate?.arrival)slideFlush();
  slideCancel();
});
slideMotion.addEventListener('change',()=>{
  if(slideMotion.matches){
    slideAnimation?.skipTransition();
    /*shared{*/if(slideUpdate)sharedDrop();
    else sharedShow?.();
    /*}else{*//*}shared*/slideUpdate?.();
  }
});
r.addEventListener('click',event=>{
  if(!slideUpdate)return;
  const source=event.target instanceof Element?event.target:event.target.parentElement;
  slideFlush();
  if(!source?.isConnected||source.closest('[inert],:disabled:not(fieldset)')){
    event.preventDefault();
    event.stopImmediatePropagation();
  }
},true);
function routeSlide(change,arrival=false){
  slideCancel();
  if(!document.startViewTransition||slideMotion.matches||document.hidden||
    !CSS.supports('selector(:active-view-transition-type(exact-push,exact-pop))'))return change();
  let trip;
  /*shared{*/const pairs=sharedPairs(),page=sharedPage(nav.stack.at(-1)),box=page?.getBoundingClientRect();
  sharedName(pairs.map(pair=>pair[0]));
  /*}else{*//*}shared*/  const update=slideUpdate=()=>{
    if(slideUpdate!==update)return;
    slideUpdate=null;
    const before=nav.stack/*page-motion{*/,leaves=pagePlays('old')/*}else{*//*}page-motion*/;
    change();
    change=null;
    if(!trip||slideAnimation!==trip)return;
    const after=nav.stack,push=after.length>before.length;
    const base=push?before:after,extended=push?after:before;
    if(extended.length===base.length+1&&base.every((e,i)=>e[0]===extended[i][0]))/*shared{*/{/*}else{*//*}shared*/
      /*page-motion{*/pageMoves(trip,push,leaves)/*}else{*/trip.types.add(push?'exact-push':'exact-pop')/*}page-motion*/;
    /*shared{*/  if(!trip.types.size)return;
      if(push)sharedPush(page,box,trip.types);
      else sharedName(pairs.map(pair=>pair[1]));
    }/*}else{*//*}shared*/else trip.skipTransition();
  };
  update.arrival=arrival;
  try{trip=slideAnimation=document.startViewTransition(update);}
  catch{/*shared{*/sharedName([]);/*}else{*//*}shared*/slideUpdate=null;return change();}
  trip.ready.catch(()=>{});
  const finish=()=>{
    if(slideAnimation!==trip)return;
    slideAnimation=null;
    /*shared{*/sharedName([]);
    /*}else{*//*}shared*/update();
  };
  trip.finished.then(finish,finish);
}
