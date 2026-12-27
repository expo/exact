((root,signal)=>{
    let selects,before;
    const capture={capture:true,signal};
    function press(e){
        if(e.defaultPrevented||e.ctrlKey||e.altKey||e.metaKey||e.isComposing||e.keyCode===229||
            e.key!=="Enter"&&e.key!==" ")return;
        const n=e.target,kind=n.getAttribute?.("data-exact-press");
        if(kind==null||n!==n.getRootNode().activeElement||e.key===" "&&kind==="link")return;
        e.preventDefault();
        if(!e.repeat)n.click();
    }
    root._exactPress=press;
    root.addEventListener("keydown",press,{signal});
    // A drag that selects text ends with a click. Quick clicks select a word too, and each is a press.
    // Shift extends an older selection, and Firefox sends no selectstart for that.
    root.addEventListener("pointerdown",e=>{selects=false;before=e.shiftKey?String(getSelection()):null},capture);
    root.addEventListener("selectstart",()=>{selects=true},capture);
    root.addEventListener("click",e=>{
        const text=e.detail===1&&String(getSelection());
        if(text&&(selects||before!==null&&text!==before)&&e.target.closest?.("[data-exact-press]"))e.stopPropagation();
    },capture);
})
