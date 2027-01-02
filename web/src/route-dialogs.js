// An open modal dialog makes the rest of the document inert and stays above it, so a dialog of a
// covered page leaves the top layer and opens again when its page returns. The page is told nothing:
// for its actions the dialog is still open. The next frame leaves time for the press that covered
// the page to close it, and comes before `routeArrive` moves the focus.
const routeDialogsLeft=new Set();
function routeDialogs(){
  const covered=node=>node.closest('$covered');
  for(const node of routeDialogsLeft){
    if(node.isConnected&&covered(node))continue;
    routeDialogsLeft.delete(node);
    if(node.isConnected&&!node.open)node.showModal();
  }
  requestAnimationFrame(()=>{
    for(const node of r.querySelectorAll('dialog:modal:not([data-route-sheet],[data-exact-closing])'))if(covered(node)){
      node.addEventListener('close',e=>e.stopImmediatePropagation(),{capture:true,once:true});
      node.close();
      routeDialogsLeft.add(node);
    }
  });
}
