{
  const accept=e=>{
    const field=e.target;
    if(e.key!=='Enter'||e.defaultPrevented||e.isComposing||e.keyCode===229||
        e.ctrlKey||e.altKey||e.metaKey||field.localName!=='input'||field.type==='checkbox'||field.form||
        field!==field.getRootNode().activeElement)return;
    const button=field.closest('dialog[open]')?.querySelector('button[data-exact-default]');
    if(!button)return;
    e.preventDefault();
    if(e.repeat||button.matches(':disabled')||button.closest('[inert],dialog:modal')?.inert)return;
    button.click();
  };
  root.addEventListener('keydown',accept);
  /*added*/
}
