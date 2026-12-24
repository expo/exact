let browserCommands;
/*module{*/function turn(body){
  const args=arguments;
/*}else{*/const commitBrowserTurn=turn;
turn=(...args)=>{
/*}module*/  const previous=browserCommands, commands=[];
  browserCommands=commands;
  let result;
  try{result=commitBrowserTurn(...args);}
  finally{browserCommands=previous;}
  if(result==='Accepted'){
    /*commit-blur{*/if(previous&&routeBlur.field)previous.push(...commands);else /*}else{*//*}commit-blur*/for(const [apply,target,key] of commands)/*reveals{*/{
      apply(target,key);
      if(apply===revealById/*seek{*/||apply===seekByKey/*}else{*//*}seek*/)r._reveals?.push(()=>apply(target,key));
    }/*}else{*/apply(target,key);/*}reveals*/
  }
  return result;
};
