// Writing to a date, time or number field restarts the part being typed, so the field keeps what
// its own keys made until the person leaves it, presses Enter or the value changes from outside.
// A number field shows a different number at once, as a text field shows corrected text.
/*typing{*/function controlTyping(n){
  return n._keys&&(n.type!=='number'||n.value===''||n.model!==''&&+n.value===+n.model);
}
/*}else{*//*}typing*/function controlKeys(n,repair){
  if(!/^(number|date|time)/.test(n.type))return;
  let timer;
  const cancel=()=>{clearTimeout(timer);timer=0;};
  // A browser can send the `change` of these keys after Enter or `blur`, so a repair waits for it.
  const end=e=>{
    if(timer)return;
    timer=setTimeout(()=>{
      timer=0;
      if(n._retired||!r.isConnected||!r.contains(n))return;
      n._keys=false;repair?.(n);
      /*control.submit*/
    });
  };
  n.addEventListener('keydown',e=>{cancel();if(e.key==='Enter')end(e);else n._keys=true;});
  // A picker's choice is complete. Its press comes before it.
  n.addEventListener('pointerdown',()=>{cancel();n._keys=false;});
  if(repair)n.addEventListener('blur',end);
}
