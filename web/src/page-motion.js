function pagePlays(part){
  return r.querySelector(`[data-exact-view-transition-${part}]:not([inert])`)?.getAttribute('data-exact-view-transition-'+part);
}
function pageMoves(trip,push,leaves){
  const plays=push?pagePlays('new'):leaves;
  if(plays&&plays!=='none'){
    document.documentElement.style.setProperty('--exact-page',plays);
    trip.types.add(push?'exact-enter':'exact-leave');
  }/*page-slide{*/else if(!plays)trip.types.add(push?'exact-push':'exact-pop');/*}else{*//*}page-slide*/
  else trip.skipTransition();
}
