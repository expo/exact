function windowDropTree(node){/*control.disconnect-intersection*//*control.drop-node-scope*//*lists{*/
  const state=windowLists.get(node);
  if(state){state.close();windowLists.delete(node);}/*}else{*//*}lists*/
  for(const child of node.children??node._slots?.values()??[])windowDropTree(child);
}
r.addEventListener('exact-retire',()=>windowDropTree(r));
