function routeLink(s){
  let href=s,away=0,refused;
  try{href=routeHref(s);}catch(error){if(!error.reason)throw error;refused=error;}
  if(refused||/^ *[^ /\\?#]/.test(s))try{
    const url=refused?0:new URL(s,location.href);
    if(!url||url.origin===location.origin)routeURL(url?url.pathname:s.trim().split(/[?#]/)[0].replaceAll('\\','/'));
  }catch({reason}){away=+(reason==='UnknownRoute');}
  if(refused&&!away)throw refused;
  return {href,'data-exact-away':away};
}
