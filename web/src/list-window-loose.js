// The items on the way are measured while the list scrolls. A write to the offset would end that
// scroll at the nearest item, so the content moves instead, and the offset follows at rest.
function windowSlip(state,offset,actual,placing){
  const {node,rail,slip=0}=state;
  let by=0;
  if(state.scrolling&&'onscrollend' in node&&!state.hold)by=actual-offset;
  else if(slip&&!placing&&!state.glide){
    if(state.calm-->0)state.queue();else by=-slip;
  }
  if(!by)return actual;
  state.slip=slip+by;
  state.inset+=by;
  rail.style.top=state.slip+'px';
  return actual-by;
}
// The browser chose the end of the scroll before it knew the lengths on the way. It stops there,
// which can be between two items by now, and then has to be asked for the nearest one.
function windowSettle(state){
  const {port}=state;
  if(state.pressed||state.glide)return;
  // A scroll starts within these frames, or the list is at an item.
  state.calm=3;
  port.scrollTo({top:port.scrollTop,behavior:'smooth'});
}
// Rows taller than their estimate move the end that the End key goes to. The rows that come into
// view there are measured before the key is done.
function windowTail(state,y){
  const {rows,slots}=state,end=Math.ceil(state.offsetAt(rows.length)-state.height);
  if(end>y)state.jump=end;
  return end>y||[...slots.keys()].some(i=>!state.measured(rows[i]?.key));
}
