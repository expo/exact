// The pointer steps of `exact test web`, sent as the browser's own input.

const bits={Alt:1,Control:2,Meta:4,Shift:8};
const codes={Shift:16,Control:17,Alt:18,Meta:91};

// Runs in the page. Finds the point that the input goes to and listens for `type` there.
function begin(host,{form,target,at},type){
  const node=host.node(target);
  if(!node)return {reason:'use a mounted test id',missing:true};
  if(!node.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}))return {reason:'reveal the element first'};
  if(node.closest('[inert]'))return {disabled:'the element is inert'};
  if(!['hover','wheel'].includes(form)&&(node.matches(':disabled')||node.closest('[aria-disabled="true"]')))
    return {disabled:'the control is disabled'};
  const box=node.getBoundingClientRect();
  const x=box.x+(at?at[0]:box.width/2),y=box.y+(at?at[1]:box.height/2),hit=document.elementFromPoint(x,y);
  if(!hit)return {reason:'the point is outside the viewport. Bring it into view with `scroll`'};
  if(!node.contains(hit)){
    let named=hit;
    while(named&&!named.dataset?.testid)named=named.parentElement;
    const name=named&&!named.contains(node)?JSON.stringify(named.dataset.testid):'<'+hit.localName+(hit.id&&'#'+hit.id)+'>';
    return {reason:getComputedStyle(node).pointerEvents==='none'?'the element has `pointer-events: none`, so '+name+' takes the pointer':
      name+' is in front and takes the pointer'};
  }
  const listening=new AbortController(),{refusals}=__exactTest,before=refusals.length;
  let received=false;
  addEventListener(type,event=>{if(event.isTrusted&&node.contains(event.target))received=true;},{capture:true,signal:listening.signal});
  self.exactGesture=()=>{
    listening.abort();
    // A pointer that was already there sends no event.
    return {received:received||form==='hover'&&node.matches(':hover'),refusal:refusals[before]};
  };
  return {x,y};
}
// Runs in the page. `true` once the row is mounted and in view.
function reveal(host,{target,key}){
  const node=host.node(target);
  if(!node)return 'use a mounted test id';
  if(!node.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}))return 'reveal the element first';
  if(key!==undefined)return host.revealRow(node,key);
  node.scrollIntoView({block:'nearest',inline:'nearest',behavior:'instant'});
  return true;
}

/** The input of one page. `browser` is the helper's own access to that page. */
export function gestures({call,evaluate,surface,observe,traverse,InputRefusal}){
  let modifiers=0;
  const page=(run,...args)=>evaluate(`(${run})(${[surface,...args.map(arg=>JSON.stringify(arg))].join()})`);
  const mouse=(type,point,more)=>call('Input.dispatchMouseEvent',{type,...point,modifiers,...more});
  async function hold(key,down){
    modifiers=down?modifiers|bits[key]:modifiers&~bits[key];
    await call('Input.dispatchKeyEvent',{type:down?'rawKeyDown':'keyUp',key,code:key+'Left',windowsVirtualKeyCode:codes[key],modifiers});
  }
  async function click(point,button='left',clickCount=1){
    for(const type of ['mousePressed','mouseReleased'])await mouse(type,point,{button,clickCount});
  }
  // The event that shows the input arrived, and how to send it.
  const forms={
    press:['click',async(point,{held=[]})=>{
      for(const key of held)await hold(key,true);
      await click(point);
      for(const key of held)await hold(key,false);
    }],
    hover:['pointermove',()=>{}],
    dblclick:['dblclick',async point=>{await click(point);await click(point,'left',2);}],
    contextmenu:['contextmenu',point=>click(point,'right')],
    wheel:['wheel',(point,{by:[deltaX,deltaY]})=>mouse('mouseWheel',point,{deltaX,deltaY})],
  };
  return async step=>{
    const {form,target,refused}=step,fail=(reason,missing=false)=>{throw new InputRefusal(form,target,reason,missing);};
    if(form==='history'){
      if(!await traverse(step.by))fail('the browser history has no such entry');
      return;
    }
    if(form==='scroll'||form==='into'){
      // A row outside the rendered window mounts after the first scroll, and can move as rows are measured.
      for(let n=0;n<20;n++){
        const shown=await page(reveal,step);
        if(typeof shown==='string')fail(shown);
        await observe('gesture');
        if(shown)return;
      }
      fail('the row did not come into view');
    }
    const [type,send]=forms[form],point=await page(begin,step,type);
    if(point.disabled&&refused)return;
    if(!('x' in point))fail(point.disabled??point.reason,point.missing);
    await mouse('mouseMoved',point);
    await send(point,step);
    await observe('gesture');
    const {received,refusal}=await evaluate('exactGesture()');
    if(!received)fail('the browser sent no `'+type+'` to the element');
    if(refused&&!refusal)fail('the app accepted the input');
    if(refusal&&!refused)fail('the app refused the input: '+refusal);
  };
}
