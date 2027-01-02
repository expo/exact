// Match the letters before the caret in order. A separator counts only at the same boundary.
function caretInside(s,t,c,b,k){
  const prefix=s.slice(c,b),from=prefix.toLowerCase(),to=t.slice(c,k).toLowerCase();
  // An offset in folded text must still name the same UTF-16 boundary in the field.
  if(from.length!==b-c||prefix.toUpperCase().length!==b-c)return;
  let p=0;
  for(const x of from){
    const at=to.indexOf(x,p),letter=/[\p{L}\p{N}]/u.test(x);
    if(at===p||at>p&&letter)p=at+x.length;
    else if(letter)return;
  }
  if(to.length!==k-c&&t.slice(c,c+p).toLowerCase().length!==p)return;
  return p&&c+p;
}
