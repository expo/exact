/*fragment{*/r/*}else{*/document/*}fragment*/.addEventListener("keydown",e=>{
/*fragment{*/const document=r.getRootNode();/*}else{*//*}fragment*/
let i=["ArrowUp","ArrowLeft","ArrowDown","ArrowRight"/*ends{*/,"Home","PageUp","End","PageDown"/*}else{*//*}ends*/].indexOf(e.key);
if(i<0||e.defaultPrevented||e.exactTabs||e.shiftKey||e.altKey||e.metaKey||e.ctrlKey||e.isComposing||e.keyCode==229)return;
let n=e.target,p=/*roving{*/group(n)/*}else{*/n.closest?.("[role=tablist]")/*}roving*/;
/*ends{*/const edge=i>3;/*}else{*//*}ends*/
/*menus{*/const menu=opens(n);
const enters=/*ends{*/!edge&&/*}else{*//*}ends*/!(i%2)&&!(p&&takes(p,i))&&automatic(menu)&&!n.closest('[data-exact-key],[data-exact-keyup],[aria-disabled=true]');
if(enters)p=menu;/*}else{*//*}menus*/
if(!p||/*roving{*/!/*ends{*/(edge?p.role=="menu":takes(p,i))/*}else{*/takes(p,i)/*}ends*//*}else{*/!(i%2)!=(p.ariaOrientation=="vertical")/*}roving*/||n!=document.activeElement||n.isContentEditable)return;
/*fragment{*/
if(!r.isConnected||!r.contains(p)||(n.closest('[data-exact-tabs]')??r.host)!==h)return;
e.exactTabs=1;
/*}else{*//*}fragment*/
/*guarded{*/if(p.hasAttribute('data-exact-key'))return;/*}else{*//*}guarded*/
/*menus{*/if(enters){
    e.preventDefault();
    const open=()=>automatic(p=opens(n))&&p.matches(':popover-open'),aim=()=>{last=i?null:p;};
    function arrow(){
        if(open())return aim();
        let click;
        const remember=e=>click=e;
        root.addEventListener('click',remember,{capture:true,once:true});
        n.click();
        root.removeEventListener('click',remember,true);
        if(click&&open())aim();
        else if(click?.defaultPrevented)click._exactArrow=arrow;
    }
    if(!open())return arrow();
    aim();
    opened=p;
    return update(p);
}/*}else{*//*}menus*/
/*roving{*/let m=members(p);/*}else{*/
let m=[...p.querySelectorAll("[role=tab]:is(button:enabled,a[href]):not(:scope [role=tablist] *,dialog:not([open]) *)")];
/*}roving*/
if(/*ends{*/edge?i>5:/*}else{*//*}ends*/i<2!=(i%2&&getComputedStyle(p).direction=="rtl"))m.reverse();
for(let j=/*ends{*/edge&&m.includes(n)?m.length-1:/*}else{*//*}ends*/m.indexOf(n);j>=0;){
    let l=m[++j%m.length];
    if(/*ends{*/edge?j==2*m.length:/*}else{*//*}ends*/l==n)return;
    if(/*roving{*/eligible(l)/*}else{*/!p.contains(l.closest("[aria-disabled=true],[inert]"))&&l.checkVisibility({visibilityProperty:1})&&[...l.getClientRects()].some(r=>r.width*r.height)/*}roving*/){
        /*ends{*/if(l==n)l.scrollIntoView({block:"nearest"});
        else /*}else{*//*}ends*/l.focus();
        if(l==document.activeElement)/*roving{*/{
            e.preventDefault();
            if(rules[p.role].press)l.click();
        }/*}else{*/e.preventDefault();/*}roving*/
        return
    }
}
});
