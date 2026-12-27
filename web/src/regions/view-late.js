let regionBare=false;
const regionLate=new Set();
function regionFill(p){
  regionBare=true;
  if(regionLate.has(p))return;
  regionLate.add(p);
  const draw=()=>{regionLate.delete(p);if(turn.bare){turn.bare();turn(()=>{});}};
  p.then(draw,error=>{
    regionFailed(error,location.pathname+location.search,false,()=>turn.bare);
    setTimeout(draw,1000);
  });
}
