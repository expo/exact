function blurActive(id){
  const node=document.activeElement;
  if(node===document.body||!r.contains(node))return;
  const domId=node.id;
  if(id===undefined||domId===id)node.blur?.();
}
