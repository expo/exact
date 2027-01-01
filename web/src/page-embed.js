const __page={
  get top(){return scrollY+r.getBoundingClientRect().top;},
  at(n){return n>0?this.top+Math.min(n,this.scrollHeight-this.clientHeight):Math.min(scrollY,this.top);},
  /*port{*/get scrollTop(){return Math.max(0,Math.min(scrollY-this.top,this.scrollHeight-this.clientHeight));},
  set scrollTop(n){document.scrollingElement.scrollTop=this.at(n);},
  get scrollLeft(){return scrollX;},
  scrollTo({left,top,behavior}){document.scrollingElement.scrollTo({left,top:top===undefined?top:this.at(top),behavior});},
  get scrollWidth(){return document.scrollingElement.scrollWidth;},
  get clientWidth(){return document.scrollingElement.clientWidth;},
  /*}else{*//*}port*/get scrollHeight(){return Math.max(r.offsetHeight,this.clientHeight);},
  get clientHeight(){return document.scrollingElement.clientHeight;},
};
