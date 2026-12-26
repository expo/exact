// A browser can send `copy` and `paste` to the body while a grid has the focus. The event belongs to
// the focused element, and the nearest action from there hears it.
function clipboardOwner(e) {
  const type = e.type.replace('before', ''), [target] = e.composedPath(), active = document.activeElement;
/*copy{*/  // The browser copies selected text. A field tells its own selection, but an email or a number
  // field has no offsets, and Chromium and Safari give its selected text as the page's.
  if (type === 'copy' && (!getSelection().isCollapsed || active?.selectionStart !== active?.selectionEnd
    || /^(email|number)$/.test(active?.type) && String(getSelection()))) return;
/*}else{*//*}copy*/  let n = !active || active === document.body || !r.contains(active) ? target : active;
  for (; n && r.contains(n); n = n.parentElement) {
    if (n._clipboard?.[type]) return n;
    // A field keeps what it can use, and a read-only one has no use for either event.
    if (!n.readOnly && (n.isContentEditable
      || n.matches('textarea,input:not([type=checkbox],[type=radio],[type=range],[type=file],[type=color])'))) return;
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
