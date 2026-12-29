// A browser stops a snapping scroll only where an element with a snap position is. Empty elements
// hold the positions of the items near the offset, near the place a script scrolls to, and at both
// ends. They keep their keys, so an item can be built or removed without a move.
function windowMarks(state,offset){
  const {node,next:rows,pitch,gap,offsetAt,rowAt,snap,marks,to}=state,count=rows.length;
  // A hard fling runs a few thousand pixels, and its browser chooses the end when it starts.
  const step=Math.ceil(6000/pitch),from=(Math.floor(rowAt(Math.max(0,offset))/step)-1)*step;
  const spans=[[from,from+3*step],[0,1],[count-1,count]];
  if(to!==undefined){
    const at=rowAt(Math.max(0,to)),page=Math.ceil(node.clientWidth/pitch)+1;
    spans.push([at-page,at+page+1]);
  }
  const drawn=[pitch,gap,state.inset,...spans].join();
  if(state.marked===rows&&state.drawn===drawn)return;
  state.marked=rows;
  state.drawn=drawn;
  if(!marks.isConnected){
    marks.ariaHidden='true';
    node.append(marks);
  }
  marks.style.cssText='position:absolute;inset-block:0;width:0;overflow-anchor:none;pointer-events:none;left:'+(state.inset??0)+'px';
  const old=state.held,held=state.held=new Map();
  for(const [first,end]of spans)for(let i=Math.max(0,first);i<Math.min(end,count);i++){
    const {key}=rows[i];
    if(held.has(key))continue;
    let mark=old?.get(key);
    if(!mark){
      mark=document.createElement('div');
      mark._k=key;
      mark._card=()=>state.slots.get(state.keys.get(key))?.firstElementChild;
      marks.append(mark);
    }
    held.set(key,mark);
    const style='position:absolute;inset-block:0;left:'+offsetAt(i)+'px;width:'+(pitch-gap)+'px;'+snap;
    if(mark.getAttribute('style')!==style)mark.setAttribute('style',style);
  }
  if(old)for(const [key,mark]of old)if(!held.has(key))mark.remove();
}
