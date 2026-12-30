// The hidden field of a canvas with inputmode="text". An input method writes its draft there, and a
// phone opens its keyboard for it. Each character reaches the surface once, as a key or as an edit.
const COMMIT=0,COMPOSE=1,DELETE=2;
/** The field always holds this, so that a phone's backspace has something to delete. */
const MARK='\u200b';

export function type(canvas,keyTarget,send,caret) {
  const listeners=new AbortController(),{signal}=listeners;
  const on=(target,type,heard)=>target.addEventListener(type,heard,{signal});
  // The page removes elements that it did not make from its own tree, but not from a shadow tree.
  const root=keyTarget.shadowRoot??keyTarget.attachShadow({mode:'open'});
  if(!root.firstChild)root.append(document.createElement('slot'));
  const box=document.createElement('div'),field=document.createElement('textarea');
  box.style.cssText='position:absolute;inset:0;overflow:clip;pointer-events:none';
  // iOS zooms to a field with smaller text.
  field.style.cssText='position:absolute;box-sizing:border-box;width:1px;height:1em;left:0;bottom:0;margin:0;padding:0;border:0;outline:0;resize:none;overflow:hidden;opacity:0;white-space:pre;font-size:16px';
  field.tabIndex=-1;
  field.spellcheck=false;
  for(const name of ['autocapitalize','autocomplete','autocorrect'])field.setAttribute(name,'off');
  const label=canvas.getAttribute('aria-label');
  if(label)field.setAttribute('aria-label',label);
  box.append(field);
  root.prepend(box);

  let draft='',passing=false,ended,timer;
  const edit=(kind,text)=>send('edit',text,kind);
  const clear=()=>{field.value=MARK;};
  const text=()=>field.value.replace(MARK,'');
  const commit=text=>{
    clearTimeout(timer);
    ended=undefined;
    if(text||draft)edit(COMMIT,text);
    draft='';
  };
  const settle=()=>{
    if(ended!==undefined)commit(ended);
  };
  const focused=()=>root.activeElement===field;
  const enter=()=>field.focus({preventScroll:true});
  /** Focuses the canvas itself. */
  const pass=()=>{
    passing=true;
    canvas.focus({preventScroll:true});
    passing=false;
  };
  /** Shows the focus on the canvas while the field has it, as the page's rules for it say. */
  const ring=shown=>{
    canvas.toggleAttribute('data-world-focused',shown);
    canvas.style.outline=shown?'auto':'';
  };
  const place=([left,top,height])=>
    Object.assign(field.style,{left:`${left}px`,top:`${top}px`,height:`${height}px`,bottom:'auto'});

  on(field,'input',event=>{
    settle();
    const now=text();
    if(!event.isComposing){
      if(!field.value)edit(DELETE,'');
      commit(now);
      return clear();
    }
    if(now===draft)return;
    draft=now;
    edit(now?COMPOSE:COMMIT,now);
  });
  // A browser ends a composition in the same way for a commit and just before a blur, which cancels.
  on(field,'compositionend',()=>{
    ended=text();
    clear();
    timer=setTimeout(settle);
  });
  on(field,'compositionstart',settle);
  on(field,'blur',()=>{
    commit('');
    clear();
    ring(false);
  });
  // Select All would leave the mark for the next Copy.
  on(field,'select',()=>{
    if(!draft)field.setSelectionRange(field.value.length,field.value.length);
  });
  // Tab goes on from the canvas, which is after the field.
  on(field,'keydown',event=>{
    settle();
    if(event.key==='Tab'&&!event.shiftKey&&!event.isComposing)pass();
  });
  on(canvas,'focus',()=>{
    if(passing)return;
    ring(canvas.matches(':focus-visible'));
    enter();
  });
  on(canvas,'mousedown',event=>event.preventDefault());
  on(canvas,'click',event=>{
    // A phone's keyboard that was closed opens again only for a new focus.
    if(event.pointerType==='touch'&&!draft)field.blur();
    enter();
  });

  clear();
  if(caret)place(caret);
  if(document.activeElement===canvas)enter();
  return {
    place,
    /** Whether the field turns this key into text. A phone can leave out which key it is. */
    takes:event=>focused()&&(event.isComposing||event.keyCode===229||event.key==='Dead'||event.code==='Unidentified'),
    /** A finger opens the keyboard by a tap, since it can also begin a drag. */
    press(event){
      if(focused())return;
      if(event.pointerType==='touch')pass();
      else canvas.focus({preventScroll:true});
    },
    close(){
      const back=focused();
      if(back)pass();
      listeners.abort();
      ring(false);
      box.remove();
    },
  };
}
