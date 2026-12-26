let fieldGraphemes;
function writeTextarea(n,value){
  const old=n.value;
  if(old===value)return;
  if(n!==n.ownerDocument?.activeElement||/*atoms{*/!n._styled&&(/*}else{*//*}atoms*/!old/*control.unsupported*//*atoms{*/)/*}else{*//*}atoms*/){n.value=value;return;}
  if(value/*control.single*/)value=value.replace(/[\r\n]/g,'');
  let i=0,end=old.length,to=value.length;
  while(i<end&&old[i]===value[i])i++;
  while(end>i&&to>i&&old[end-1]===value[to-1]){
    end--;
    to--;
  }
  let {selectionStart:first,selectionEnd:last,selectionDirection}=n;
  if(last>i){
    last=to+Math.max(0,last-end);
    /* Shift a selection in the unchanged suffix. Drop a selection over new text. */
    first=first>=end?first+to-end:last;
  }
  /* At a boundary inside a character, keep the whole character. */
  let chars;
  const after=p=>{
    if(!p||p===value.length||!/[^\x00-\x7f]|\r\n/.test(value.slice(p-1,p+1)))return p;
    if(!globalThis.Intl?.Segmenter)return value.length;
    chars??=(fieldGraphemes??=new globalThis.Intl.Segmenter()).segment(value);
    const c=chars.containing(p-1);
    return c.index+c.segment.length;
  };
  if(first!==after(first)||first!==last&&last!==after(last))first=last=after(Math.max(last,to));
/*atoms{*/  if(n._styled)return n._styled.rewrite(value,first,last);
/*}else{*//*}atoms*/  n.setRangeText(to>i?value.slice(i,to):'',i,end);
  n.setSelectionRange(first,last,selectionDirection);
}
