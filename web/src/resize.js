const resizeTargets=new Map(),heldResizes=new Set();
const resizeDepth=node=>{let depth=0;for(;node;node=node.parentElement)depth++;return depth;};
const elementResize=new ResizeObserver(entries=>{
  const runs=[];
  let cut=Infinity;
  for(const {target:node,borderBoxSize} of entries){
    const target=resizeTargets.get(node);
    if(!target||!r.contains(node))continue;
    const {inlineSize:width,blockSize:height}=borderBoxSize[0];
    if(target.width===width&&target.height===height)continue;
    target.width=width;
    target.height=height;
    cut=Math.min(cut,resizeDepth(node));
    runs.push([target,{target:node,width,height,stopPropagation(){}}]);
  }
  if(!runs.length)return;
  // In this frame the browser measures only deeper elements again, and raises an error if an
  // action resized or mounted another one. Those wait for the next frame.
  queueMicrotask(()=>{
    if(!heldResizes.size)requestAnimationFrame(()=>{
      for(const node of heldResizes)elementResize.observe(node,{box:'border-box'});
      heldResizes.clear();
    });
    for(const node of resizeTargets.keys())if(resizeDepth(node)<=cut){
      heldResizes.add(node);
      elementResize.unobserve(node);
    }
  });
  for(const [target,event] of runs)if(resizeTargets.get(event.target)===target)target.run(event);
});
function observeElement(node,run){
  resizeTargets.set(node,{run});
  elementResize.observe(node,{box:'border-box'});
}
function retireResize(node){
  if(resizeTargets.delete(node)){
    heldResizes.delete(node);
    elementResize.unobserve(node);
  }
}
