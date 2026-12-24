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
    /*kept{*/const kept=commands.length?r._kept:null;
    const placed=kept?.nodes().map(node=>[node,node.scrollLeft,node.scrollTop])??[];
    /*}else{*//*}kept*//*commit-blur{*/if(previous&&routeBlur.field)previous.push(...commands);else /*}else{*//*}commit-blur*/for(const [apply,target,key] of commands)apply(target,key);
    /*kept{*/for(const [node,left,top] of placed){
      const now=[node.scrollLeft,node.scrollTop];
      if(now[0]!==left||now[1]!==top)kept.set(node,now);
    }/*}else{*//*}kept*/
  }
  return result;
};
