let $textsChoice='';
function validLocale(tag){
  return typeof tag==='string'&&tag.length<=64&&(tag===''||/^[A-Za-z0-9]+(-[A-Za-z0-9]+)*$/.test(tag));
}
try{
  const tag=localStorage.getItem($textsKey);
  if(validLocale(tag))$textsChoice=tag;
}catch(e){console.warn('Cannot read the language preference',e);}
function setLocale(tag){
  if(!validLocale(tag))throw Error('setLocale expects a BCP 47 tag or the empty string');
  browserCommands.push([$textsKeep,tag]);
}
function $textsKeep(tag){
  if(tag===$textsChoice)return;
  $textsChoice=tag;
  try{
    if(tag)localStorage.setItem($textsKey,tag);
    else localStorage.removeItem($textsKey);
  }catch(e){console.warn('Cannot save the language preference',e);}
  $textsSelect();
}
