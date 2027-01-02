// A request page writes an answer into the markup as a field's default. Here the answer
// comes later, so the default follows the bound value until somebody edits the field.
function controlRepair(n,write){
  /*select{*/if(n.localName==='select'){
    // A select that has just mounted has no default yet.
    const rows=[...n.options],marked=rows.find(o=>o.defaultSelected),kept=n.model!==undefined&&(!marked||marked.selected);
    controlPaint(n,write);
    if(kept)for(const o of rows)if(o.defaultSelected!==o.selected)o.defaultSelected=o.selected;
    return;
  }
  /*}else{*//*}select*//*checked{*/if(n.type==='checkbox'){
    const kept=n.checked===n.defaultChecked;
    controlPaint(n,write);
    if(kept&&n.defaultChecked!==n.model)n.defaultChecked=n.model;
    return;
  }
  /*}else{*//*}checked*/let cold=n.defaultValue;
  /*range{*/if(n.type==='range'){const copy=n.cloneNode();copy.value=cold;cold=copy.value;}
  /*}else{*//*}range*/const kept=n.value===cold;
  controlPaint(n,write);
  if(kept&&!n.composing&&n.model!==undefined&&n.defaultValue!==n.model)n.defaultValue=n.model;
}
