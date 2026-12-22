// Read a move before the rail or its rows change. A resize can clamp the
// last displayed offset without the reader choosing to follow the end.
function windowTail(row,port){
  if(!row.windowFollow)return;
  let placed,pinned;
  return {
    observe(){
      const y=port.scrollTop,end=port.scrollHeight-port.clientHeight;
      if(placed!==undefined&&Math.abs(y-Math.min(placed,end))*devicePixelRatio>1)
        pinned=Math.abs(end-y)*devicePixelRatio<=1;
      placed=y;
    },
    offset(state,normal,height){
      const count=state.next.length;
      if(!count)return normal;
      const bottom=row.windowEndPadding?parseFloat(getComputedStyle(port).paddingBottom)||0:0;
      const end=Math.max(-(state.inset??0),state.offsetAt(count)+bottom-height);
      pinned??=Math.abs(normal-end)*devicePixelRatio<=1;
      return pinned?end:normal;
    },
    placed(){placed=port.scrollTop;}
  };
}
