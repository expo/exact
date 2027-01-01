/*math{*/let revealStyle;/*}else{*//*}math*/
function revealPercent(value,size){
  /*math{*/
  // Computed CSS keeps mixed lengths as math. Give the browser the percentage
  // basis so it can reduce the expression to pixels without laying out a box.
  if(!value.endsWith('%')){
    const style=revealStyle??=document.createElement('div').style;
    style.width=value.replace(/(-?[\d.]+(?:e[+-]?\d+)?)%/gi,(_,n)=>n*size/100+'px');
    return Math.max(0,parseFloat(style.width.replace(/^calc\(/,'')));
  }
  /*}else{*//*}math*/
  return parseFloat(value)*size/100;
}
