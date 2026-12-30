/*labels{*/// A label can contain several Markdown runs. Visit the text nodes in order once per layer.
function textRanges(node){
  const walker=document.createTreeWalker(node,NodeFilter.SHOW_TEXT);
  let part=walker.nextNode(),base=0;
  function point(index){
    while(index>base+part.length){
      base+=part.length;
      part=walker.nextNode();
    }
    return [part,index-base];
  }
  return (from,to)=>{
    const range=document.createRange();
    range.setStart(...point(from));
    range.setEnd(...point(to));
    return range;
  };
}
// Keep the original ranges. A field range can be opaque and a DOM range can lose its wrapper.
const paintedRanges=new Map();
/*}else{*//*}labels*/function syncDecorations(n,row){
  const field=n.value!==undefined;
  if(field&&!n.createValueRange/*fonts{*//*}else{*/||!globalThis.CSS?.highlights/*}fonts*/)return;
  if(field&&!n._decorated)for(const kind of ['input','compositionend','focusout'])
    // The field's own handler runs first, and it can write the text back.
    n.addEventListener(kind,()=>syncDecorations(n,n._decorated));
  n._decorated=row;
/*fonts{*/  // A composition moves the ranges with the text that it changes.
  if(row.fonts&&n._styled?.follow()||!globalThis.CSS?.highlights)return;
/*}else{*//*}fonts*//*labels{*/  for(const [mark,[owner,highlight]] of paintedRanges)if(owner===n||!owner.isConnected){
    highlight.delete(mark);
    paintedRanges.delete(mark);
  }
/*}else{*/  for(const [name,marks] of CSS.highlights)if(name.startsWith('exact-'))
    for(const mark of marks)if(/*fonts{*/
      // WebKit can return a fresh Range wrapper without `field`.
      !(mark.field??=mark.startContainer?.parentElement?.closest('[data-exact-fonts]'))||
      /*}else{*//*}fonts*/mark.field===n||!mark.field.isConnected)marks.delete(mark);
/*}labels*/
/*fonts{*/  const layers=decorationLayers(n,row),length=(n.value??n.textContent).length;
  if(!layers)return;
/*}else{*//*layers*//*}fonts*/  for(const [layer,marks] of Object.entries(layers)){
/*labels{*/    const range=field?null:textRanges(n);
/*}else{*//*}labels*/    for(let i=0,j;i<length;i=j){
      for(j=i+1;j<length&&marks[j]===marks[i];)j++;
      if(!marks[i])continue;
      const name='exact-'+marks[i],mark=/*labels{*/range?range(i,j):/*}else{*//*}labels*/n.createValueRange(i,j);
      if(!CSS.highlights.has(name))CSS.highlights.set(name,new Highlight());
      const highlight=CSS.highlights.get(name).add(mark);
/*labels{*/      paintedRanges.set(mark,[n,highlight]);
/*}else{*/      mark.field=n;
/*}labels*/      // A line takes the colour of the text below it.
      if(layer>'c')highlight.priority=1;
    }
  }
}
/*fonts{*/function decorationLayers(n,row){
/*layers*/  return layers;
}
// The runs of a field whose decorations change its letters. Each run has one font, and each line
// break is a run of its own.
function decoratedRuns(n){
  const text=n.value,row=n._decorated,runs=[],lines=[];
  const layers=row?Object.values(decorationLayers(n,{...row,paints:row.fonts})??{}):[];
  for(let i=0,j;i<text.length;i=j){
    const end=text[i]==='\n';
    for(j=i+1;!end&&j<text.length&&text[j]!=='\n'&&layers.every(fonts=>fonts[j]===fonts[i]);)j++;
    runs.push([i,j,text.slice(i,j),end?'':layers.map(fonts=>fonts[i]??'').join('')]);
    if(end)lines.push([j]);
  }
  n._pairs=[];n._indents=[];
  n._lines=text?[...lines,[text.length+1]]:null;
  return runs;
}/*}else{*//*}fonts*/