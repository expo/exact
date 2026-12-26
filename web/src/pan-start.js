// Whether a contact lands where `-exact-pan-start` lets the pan of `el` start.
function startsPan(el, {clientX, clientY}) {
  let [side, length] = (el.dataset.exactPanStart ?? 'auto').split(' ');
  if (!length) return true;
  if (side.startsWith('inline-')) {
    side = (side === 'inline-start') === (getComputedStyle(el).direction === 'rtl') ? 'right' : 'left';
  }
  const box = el.getBoundingClientRect();
  const inset = {left:clientX - box.left, right:box.right - clientX, top:clientY - box.top, bottom:box.bottom - clientY}[side];
  return inset <= parseFloat(length);
}
