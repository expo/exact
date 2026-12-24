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
    /*commit-blur{*/if(previous&&routeBlur.field)previous.push(...commands);else /*}else{*//*}commit-blur*/for(const [apply,target,key] of commands)/*scroll-command{*/if(r._after&&(/*control.scrolls*/))r._after.push(()=>apply(target,key));else /*}else{*//*}scroll-command*/apply(target,key);
  }
  return result;
};
