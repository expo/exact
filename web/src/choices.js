// A `select multiple` whose state is the `selected` attribute of its options. A person's choice
// makes an option ignore that attribute, so the property is set again whenever they differ.
function attachChoices(n,run){
  const differs=o=>o.selected!==o.defaultSelected;
  // A choice from before the script, or one that the browser restored.
  let early=[...n.options].some(differs);
  const settle=()=>{if(!early)for(const o of n.options)if(differs(o))o.selected=o.defaultSelected;};
  const send=e=>{
    try{run({type:'change',target:{value:n.value},values:Array.from(n.selectedOptions,o=>o.value),stopPropagation:()=>e?.stopPropagation()});}
    finally{settle();}
  };
  n.addEventListener('change',e=>{early=false;send(e);});
  new MutationObserver(settle).observe(n,{subtree:true,childList:true,attributeFilter:['selected']});
  if(early)setTimeout(()=>{if(early){early=false;send();}});
}
