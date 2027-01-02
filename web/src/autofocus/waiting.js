{
// The browser passes over a field that is disabled when the page appears. Focus it
// when an answer enables it, unless the focus has moved or a fragment has a target.
const root=/*root*/null,types=['focusin','click'];
const waits=root.querySelectorAll('[autofocus]:disabled'),free=()=>document.activeElement===document.body;
const stop=e=>{
  if(!e.isTrusted)return;
  enabled.disconnect();
  for(const type of types)removeEventListener(type,stop,true);
};
const enabled=new MutationObserver(()=>{
  for(const node of waits)if(free()&&!node.matches(':disabled'))node.focus({preventScroll:true});
});
if(waits.length&&free()&&!navigator.userActivation?.hasBeenActive&&!document.querySelector(':target')){
  enabled.observe(root,{subtree:true,attributeFilter:['disabled']});
  for(const type of types)addEventListener(type,stop,true);
}
}
