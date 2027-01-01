function revealPercent(value,size){
  /*math{*/
  // Computed CSS keeps mixed lengths as math. Give the browser the percentage
  // basis so it can reduce the expression to pixels without laying out a box.
  if(!value.endsWith('%')){
    const revealStyle=document.createElement('div').style;
    revealStyle.width=value.replace(/(-?[\d.]+(?:e[+-]?\d+)?)%/gi,(_,n)=>n*size/100+'px');
    const px=parseFloat(revealStyle.width.replace(/^calc\(/,''));
    return Number.isFinite(px)?Math.max(0,px):0;
  }
  /*}else{*//*}math*/
  return parseFloat(value)*size/100;
}
