/* A tab that cannot take the reset of another one leaves the screen of the last person. The next
   document starts with the saved settings and keeps nothing from a login named '-'. If those
   settings are still the old ones, or the page around the app is not ours, the app stays empty. */
function routeFenceLeave(){
  console.error(turn.error);
  hidden=true;
  r.replaceChildren();
  routeAuthGen='-';
  /*fresh{*/routeAfTab();
  /*}else{*//*}fresh*/try{writeRecord({});}catch{}
  /*confirms-leave{*/removeEventListener('beforeunload',leaveUnload);
  /*}else{*//*}confirms-leave*//*embed{*//*}else{*/if(!routeAfRead()?.lost)location.reload();/*}embed*/
}
