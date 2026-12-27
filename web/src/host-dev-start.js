// The applied projection is also the revision boundary; unchanged turns publish nothing.
// A held page (the helper's EXACT_SESSION_HOLD_PRESENTATION) applies and never presents.
let hostApplied=0,hostPresented=0,hostStamp=null,hostInput={},hostReading=false;
let hostAdoptionAgrees=true;
function hostAdvance(){
  const revision=++hostApplied;
  if(typeof requestAnimationFrame==='function'&&!self.exactSessionHeld)requestAnimationFrame(()=>requestAnimationFrame(()=>{hostPresented=Math.max(hostPresented,revision);}));
}
// A styled editor cancels a trusted `beforeinput`, makes the edit itself and then sends `input`.
let hostEdited;
addEventListener('beforeinput',event=>{if(event.isTrusted)hostEdited=event.target._styled&&event.target;},true);
for(const kind of ['click','input','popstate'])addEventListener(kind,event=>{hostInput[kind]={trusted:event.isTrusted||kind==='input'&&!!hostEdited&&event.target===hostEdited,serial:(hostInput[kind]?.serial||0)+1};},true);
const hostCommit=commitView;
commitView=()=>{
