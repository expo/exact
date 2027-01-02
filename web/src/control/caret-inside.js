// The caret in rewritten text t[c..k], after the letters that stood before it in s[c..b]. A
// separator counts only where the new text has it too. False if a letter is gone or none was there.
function caretInside(s,t,c,b,k){
  let p=c;
  for(const x of s.slice(c,b).toLowerCase()){
    const at=t.slice(p,k).toLowerCase().indexOf(x),letter=/[\p{L}\p{N}]/u.test(x);
    if(!at||at>0&&letter)p+=at+x.length;
    else if(letter)return;
  }
  return p>c&&p;
}
