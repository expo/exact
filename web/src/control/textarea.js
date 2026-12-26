function writeTextarea(n,value){
  const old=n.value;
  if(old===value)return;
  if(n!==n.ownerDocument?.activeElement||!old||n.selectionStart==null||typeof n.setRangeText!=='function'){n.value=value;return;}
  if(value&&n.localName==='input')value=value.replace(/[\r\n]/g,'');
  let i=0,end=old.length,to=value.length;
  while(i<end&&old[i]===value[i])i++;
  while(end>i&&to>i&&old[end-1]===value[to-1]){
    end--;
    to--;
  }
  let {selectionStart:a,selectionEnd:b,selectionDirection:d}=n;
  n.setRangeText(value.slice(i,to),i,end);
  if(b>i){
    b=to+Math.max(0,b-end);
    a=a>=end?a+to-end:b;
  }
  if(b&&a<value.length&&/[^ -~]/.test(value)){
    const chars=Intl.Segmenter&&new Intl.Segmenter().segment(value);
    if(!chars)a=b=value.length;
    else if(chars.containing(a)?.index<a||chars.containing(b)?.index<b){
      const tail=chars.containing(Math.max(b,to)-1);
      a=b=tail.index+tail.segment.length;
    }
  }
  n.setSelectionRange(a,b,d);
}
