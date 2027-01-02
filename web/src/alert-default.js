{
const alert='dialog[role=alertdialog]',preferred='button[data-exact-default]';
function opening({target:dialog,newState}) {
  if(newState!=='open'||!dialog.matches(alert)||dialog.querySelector('input:not([type=checkbox]),[autofocus]'))return;
  const button=dialog.querySelector(preferred);
  if(!button)return;
  // The browser skips disabled buttons. Don't give Return to a neighbour on open.
  if(button.matches(':disabled,[inert]')){
    dialog.addEventListener('focusin',()=>dialog.focus(),{once:true});
  }else{
    button.autofocus=true;
    button.addEventListener('focus',()=>button.autofocus=false,{once:true});
  }
}
function enter(e) {
  if(e.key!=='Enter'||e.defaultPrevented||e.isComposing||e.keyCode===229||e.altKey||e.ctrlKey||e.metaKey||e.shiftKey)return;
  const field=e.target,dialog=field.closest('dialog');
  if(!dialog?.open||!dialog.matches(alert))return;
  if(field!==dialog&&(!field.matches('input')||field.form||field.type==='checkbox'))return;
  const button=dialog.querySelector(preferred);
  if(!button)return;
  e.preventDefault();
  if(!e.repeat&&button.getClientRects().length&&!button.closest('[inert]'))button.click();
}
root.addEventListener('beforetoggle',opening,true);
root.addEventListener('keydown',enter);
/*added*/
}
