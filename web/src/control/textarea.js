function writeTextarea(n,value){
  const old=n.value;
  if(old===value)return;
  if(n!==n.ownerDocument?.activeElement||!old||(n.localName!=='textarea'&&!/^(text|search|url|tel|password)$/.test(n.type))||typeof n.setRangeText!=='function'){n.value=value;return;}
  if(n.localName==='input')value=value.replace(/[\r\n]/g,'');
  let from=0,end=old.length,to=value.length;
  while(from<end&&old[from]===value[from])from++;
  while(end>from&&to>from&&old[end-1]===value[to-1]){
    end--;
    to--;
  }
  const {selectionStart,selectionEnd,selectionDirection}=n;
  const carry=p=>p<=from?p:to+Math.max(0,p-end);
  n.setRangeText(from===to?'':value.slice(from,to),from,end);
  n.setSelectionRange(carry(selectionStart),carry(selectionEnd),selectionDirection);
}
