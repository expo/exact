(root=>{
    function press(e){
        const n=e.target;
        if(e.defaultPrevented||e.ctrlKey||e.altKey||e.metaKey||e.isComposing||e.keyCode===229||
            e.key!=="Enter"&&e.key!==" "||!n.hasAttribute?.("data-exact-press")||
            n!==n.getRootNode().activeElement||e.key===" "&&/^\s*link(?:\s|$)/i.test(n.role))return;
        e.preventDefault();
        if(!e.repeat)n.click();
    }
    root._exactPress=press;
    root.addEventListener("keydown",press);
})
