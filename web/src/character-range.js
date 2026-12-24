const graphemes=new Intl.Segmenter(undefined,{granularity:'grapheme'});
const rightToLeft=/[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufefc\ud802\ud803\ud83a\ud83b]/;
// Browsers name the caret nearest to a point. Test the character on each side of it.
function characterRange(e,node){
  // A menu from the keyboard has no point. Chromium gives it no button, Firefox its source.
  if(e.type==='contextmenu'&&(e.button<0||e.mozInputSource===6))return null;
  const {clientX:x,clientY}=e,root=node.getRootNode(),range=document.createRange();
  const shown=node.textContent,characters=graphemes.segment(shown);
  function select(character){
    const texts=document.createTreeWalker(node,NodeFilter.SHOW_TEXT);
    let text=texts.nextNode(),offset=character.index;
    while(offset>=text.length){offset-=text.length;text=texts.nextNode();}
    range.setStart(text,offset);
    const line=parseFloat(getComputedStyle(text.parentNode).lineHeight)||0;
    offset+=character.segment.length;
    while(offset>text.length){offset-=text.length;text=texts.nextNode();}
    range.setEnd(text,offset);
    return line;
  }
  for(let y=clientY,middle;;y=middle){
    const caret=document.caretPositionFromPoint?.(x,y,{shadowRoots:root.host?[root]:[]});
    const near=caret?[caret.offsetNode,caret.offset]:
      (r=>r&&[r.startContainer,r.startOffset])(document.caretRangeFromPoint?.(x,y));
    if(!near||!node.contains(near[0]))return null;
    range.setStart(node,0);
    range.setEnd(...near);
    const at=range.toString().length;
    const candidates=[characters.containing(at-1),characters.containing(at)];
    // At the edge of a line the caret can belong to the other end of a run.
    if(rightToLeft.test(shown))candidates.push(...characters);
    const again=middle!==undefined;
    for(const character of candidates){
      if(!character)continue;
      const line=select(character);
      for(const b of range.getClientRects()){
        const centre=b.top+b.height/2;
        if(Math.abs(clientY-centre)*2>Math.max(b.height,line))continue;
        if(x>=b.left&&x<b.right){
          const [,start,end]=readerSelection(node,range,false);
          return [start,end];
        }
        middle??=centre;
      }
    }
    // WebKit names the end of the text for a point between the last glyphs and the line's edge.
    if(again||middle===undefined)return null;
  }
}
