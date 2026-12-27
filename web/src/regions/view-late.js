let regionBare=false;
const regionLate=new Set();
function regionFill(name){
  regionBare=true;
  if(regionLate.has(name))return;
  regionLate.add(name);
  const draw=()=>{regionLate.delete(name);if(turn.bare){turn.bare();turn(()=>{});}};
  regionModule(name).then(draw,error=>{
    regionFailed(error,location.pathname+location.search,false,()=>turn.bare);
    setTimeout(draw,1000);
  });
}
