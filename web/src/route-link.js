function routeLink(s){
  let href=s,away=0,refused;
  try{href=routeHref(s);}catch(error){if(!error.reason)throw error;refused=error;}
  if(refused||/^ *https?:/i.test(s))try{
    const url=new URL(s,location.href);
    if(url.origin===location.origin)routeURL(url.pathname);
  }catch({reason}){away=+(reason==='UnknownRoute');}
  if(refused&&!away)throw refused;
  return {href,'data-exact-away':away};
}
