// Paint the ranges an app computed for a field's text (LLP 1114.007). A browser without
// `createValueRange` or custom highlights shows the plain text.
function syncDecorations(n,row){
  if(!n.createValueRange||!globalThis.CSS?.highlights)return;
  if(!n._decorated)for(const kind of ['input','compositionend','focusout'])
    // The field's own handler runs first, and it can write the text back.
    n.addEventListener(kind,()=>syncDecorations(n,n._decorated));
  n._decorated=row;
  for(const [name,marks] of CSS.highlights)if(name.startsWith('exact-'))
    for(const mark of marks)if(mark.field===n||!mark.field.isConnected)marks.delete(mark);
  const {decorations:[value,spans],paints}=row,text=n.value,length=text.length;
  if(!spans.every(span=>Number.isFinite(span[1])&&Number.isFinite(span[2])))return;
  // The one replacement between the app's text and this one moves the ends as a DOM `Range` moves them.
  let from=0,end=value.length,to=length;
  while(from<end&&from<to&&value[from]===text[from])from++;
  // Two emoji can share one half of a surrogate pair, and an end never stands between the halves.
  if(value.codePointAt(from-1)>0xffff)from--;
  while(end>from&&to>from&&value[end-1]===text[to-1]){end--;to--;}
  if(end>from&&value.codePointAt(end-1)>0xffff){end++;to++;}
  const moved=p=>{
    p=Math.min(Math.max(Math.trunc(p),0),value.length);
    return p<=from?p:p<end?from:p+to-end;
  };
  // A later span wins for each colour it sets, and lines add up.
  const layers={};
  for(const [name,...ends] of spans)for(const [layer,highlight] of Object.entries(paints[name]??{}))
    (layers[layer]??=Array(length).fill()).fill(highlight,...ends.map(moved));
  for(const [layer,marks] of Object.entries(layers))for(let i=0,j;i<length;i=j){
    for(j=i+1;j<length&&marks[j]===marks[i];)j++;
    if(!marks[i])continue;
    const name='exact-'+marks[i],mark=n.createValueRange(i,j);
    mark.field=n;
    if(!CSS.highlights.has(name))CSS.highlights.set(name,new Highlight());
    const highlight=CSS.highlights.get(name).add(mark);
    // A line takes the colour of the text below it.
    if(layer>'c')highlight.priority=1;
  }
}
