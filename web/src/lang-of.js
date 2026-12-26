function langOf(id,key,page){
  return focusById(id,key,node=>{
    for(;node;node=node.parentNode??node.host){
      const lang=node.getAttribute?.('lang');
      if(lang!=null)return lang;
    }
  },true)??page;
}
