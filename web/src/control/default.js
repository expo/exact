// A request page writes an answer into the markup as a field's default. Here the answer
// comes later, so the default follows the bound value until somebody edits the field.
function controlRepair(n,write){
  if(n._late===undefined){
    n._late=/^n?(/*sites*/)(?!\d)/.test(n._k??n.dataset.k??n.dataset.x);
    if(n._late)n.addEventListener('input',()=>{n._late=false;},true);
  }
  /*select{*/if(n.localName==='select'){
    // A select that has just mounted has no default yet.
    const rows=[...n.options],marked=rows.find(o=>o.defaultSelected);
    n._late&&=!marked||marked.selected;
    controlPaint(n,write);
    if(n._late&&n.model!==undefined)for(const o of rows)if(o.defaultSelected!==o.selected)o.defaultSelected=o.selected;
    return;
  }
  /*}else{*//*}select*//*checked{*/if(n.type==='checkbox'){
    n._late&&=n.checked===n.defaultChecked;
    controlPaint(n,write);
    if(n._late&&n.defaultChecked!==n.model)n.defaultChecked=n.model;
    return;
  }
  /*}else{*//*}checked*/let cold=n.defaultValue;
  /*range{*/if(n.type==='range'){const copy=n.cloneNode();copy.value=cold;cold=copy.value;}
  /*}else{*//*}range*/n._late&&=n.value===cold;
  controlPaint(n,write);
  if(n._late&&!n.composing&&n.model!==undefined&&n.defaultValue!==n.model)n.defaultValue=n.model;
}
