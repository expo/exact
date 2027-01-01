if(navigator.wakeLock){
  const root=/*root*/null,holder='[data-exact-wakelock="screen"]';
  let request;
  async function take(){
    try{return await navigator.wakeLock.request('screen');}
    catch{console.warn('wakelock: the browser declined to keep the screen awake.');}
  }
  function release(){
    // A grant can arrive after this page has hidden and opened again. Release only that grant.
    request?.then(lock=>lock?.release()).catch(()=>{});
    request=null;
  }
  // An embedded app can sit in a shadow tree below the element in full screen.
  function inside(stage,node){
    for(let part=node;part;part=part.getRootNode().host)if(stage.contains(part))return true;
    return false;
  }
  function settle(){
    if(document.visibilityState==='visible'){
      const full=root.getRootNode().fullscreenElement??document.fullscreenElement;
      for(const node of root.querySelectorAll(holder)){
        if(full&&!inside(full,node)&&!node.closest('dialog:modal'))continue;
        if(node.closest('/*covered*/'))continue;
        if(node.checkVisibility?.({visibilityProperty:true})??(node.getClientRects().length&&getComputedStyle(node).visibility==='visible')){
          request??=take();
          return;
        }
      }
    }
    release();
  }
  // A text edit changes no holder. Check only the subtrees that moved or changed display.
  const contains=node=>node.nodeType===1&&(node.matches(holder)||node.querySelector(holder));
  const changes=new MutationObserver(records=>{
    for(const m of records){
      if(m.attributeName){
        if(m.attributeName==='data-exact-wakelock'||contains(m.target))return settle();
      }else if([...m.addedNodes,...m.removedNodes].some(contains))return settle();
    }
  });
  changes.observe(root,{subtree:true,childList:true,attributeFilter:['data-exact-wakelock','class','style','hidden','inert','open','data-route-pane','data-route-top','navigationpresentation']});
  document.addEventListener('visibilitychange',settle);
  document.addEventListener('fullscreenchange',settle);
  root.addEventListener('toggle',settle,true);
  window.addEventListener('resize',settle);
  /*added*/
  settle();
}
