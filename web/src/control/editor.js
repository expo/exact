function controlEditor(n){
  /*control.ime*/
  if(n._editor)return;n._editor=true;
  /*control.report*//*control.editor-input*/
  n.addEventListener('compositionstart',()=>{
    /*control.start-live*/
    n.composing=true;/*control.hold-start*//*control.prior*//*control.report-start*/
  });
  function finish(e){
    if(!n.composing)return;
    /*control.end-live*/
    /*control.hold-end*//*control.report-end*//*control.commit*/
    n.composing=false;
    /*control.debt*//*control.settle*//*control.end-mark*/
  }
  n.addEventListener('compositionend',finish);
  n.addEventListener('focusout',()=>{if(!document.hidden)finish({type:'compositionend',stopPropagation(){}});});
  /*control.blur*/
}
