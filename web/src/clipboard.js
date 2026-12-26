// A browser sends `copy` and `paste` to the start of the selection, or to the body when nothing is
// selected, also while a grid has the focus. Selected text keeps its copy. Otherwise the event
// belongs to the focused element, and the nearest action from there hears it.
function clipboardOwner(e) {
  const type = e.type.replace('before', ''), [target] = e.composedPath(), active = document.activeElement;
  const selected = type === 'copy' && !getSelection().isCollapsed && target !== document.body;
  let n = selected || !active || active === document.body || !r.contains(active) ? target : active;
  for (; n && r.contains(n); n = n.parentElement) {
    if (n._clipboard?.[type]) return n;
    // A field keeps what it can use: a read-only one has no paste, and copies only a selection.
    if ((n.isContentEditable || n.matches('textarea,input:not([type=checkbox],[type=radio],[type=range],[type=file])'))
      && !(n.readOnly && (type === 'paste' || n.selectionStart === n.selectionEnd))) return;
  }
}
// Safari sends `copy` without a selection, and `paste` outside a field, only after this answer.
function clipboardReady(e) {
  if (clipboardOwner(e)) e.preventDefault();
}
function clipboardHear(e) {
  const n = !e.defaultPrevented && !e._clipboard && clipboardOwner(e);
  if (!n) return;
  e._clipboard = true;
  r._copying = e.type === 'copy' && e;
  try { n._clipboard[e.type](e); }
  finally { r._copying = null; }
}
/*copy{*/document.addEventListener('beforecopy', clipboardReady);
document.addEventListener('copy', clipboardHear);
/*}else{*//*}copy*//*paste{*/document.addEventListener('beforepaste', clipboardReady);
document.addEventListener('paste', clipboardHear);
/*}else{*//*}paste*/
