// A browser drops the spaces around an address that a script sets, so compare the field with
// what it can hold. A `url` field keeps the spaces that a person types.
function controlText(n,text){
  if(!/\s/.test(text)||n.value===text||!/^(email|url)$/.test(n.type))return text;
  const copy=n.cloneNode();
  copy.value=text;
  return copy.value;
}
