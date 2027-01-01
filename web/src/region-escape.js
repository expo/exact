// Opens the route session at this address, and then lets it answer the Escape.
let regionLeaving;
function regionEscape(){
  if(!regionState.door){regionState.held=regionEscape;return;}
  if(navigation.transition||regionLeaving&&!regionLeaving.signal.aborted)return;
  const leaving=new AbortController(),{signal}=leaving;
  navigation.addEventListener('navigate',({navigationType,destination})=>{
    /* The session can correct the address as it opens. Any other navigation goes first. */
    if(navigationType!=='replace'||!destination.sameDocument)leaving.abort();
  },{capture:true,signal});
  regionState.door({navigationType:'escape',canIntercept:true,downloadRequest:null,destination:{url:location.origin+regionState.stack.at(-1)[2]+location.hash},signal,
    intercept({handler}){
      regionLeaving=leaving;
      handler().then(()=>regionState.escape(),error=>{if(!signal.aborted)console.error(error);leaving.abort();});
    }});
}
addEventListener('keydown',e=>{
  if(e.key!=='Escape'||e.defaultPrevented||e._keyModal||regionState.escape||r.querySelector('dialog:modal,:popover-open')||!r.querySelector('[data-route-modal]:not([inert])'))return;
  e.preventDefault();
  regionEscape();
});
