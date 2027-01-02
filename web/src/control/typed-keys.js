// Writing to a date, time or number field restarts the part being typed, so the field keeps what
// its own keys made until the person leaves it, presses Enter or the value changes from outside.
// A number field shows a different number at once, as a text field shows corrected text.
function controlTyping(n){
  return n._keys&&(n.type!=='number'||n.value===''||n.model!==''&&+n.value===+n.model);
}
function controlKeys(n){
  if(!/^(number|date|time)/.test(n.type))return;
  // A browser can send the `change` of these keys after Enter or `blur`, so a repair waits for it.
  const end=e=>setTimeout(()=>{
    n._keys=false;controlRepair(n);
    /*control.submit*/
  });
  n.addEventListener('keydown',e=>{if(e.key==='Enter')end(e);else n._keys=true;});
  // A picker's choice is complete. Its press comes before it.
  n.addEventListener('pointerdown',()=>{n._keys=false;});
  n.addEventListener('blur',end);
}
