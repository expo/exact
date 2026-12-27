const __page={
  get top(){return scrollY+r.getBoundingClientRect().top;},
  at(n){return n===undefined?Math.min(scrollY,this.top):this.top+n;},
  get scrollTop(){return Math.max(0,Math.min(scrollY-this.top,this.scrollHeight-this.clientHeight));},
  set scrollTop(n){document.scrollingElement.scrollTop=this.at(n);},
  get scrollLeft(){return scrollX;},
  set scrollLeft(n){document.scrollingElement.scrollLeft=n;},
  get scrollWidth(){return document.scrollingElement.scrollWidth;},
  get scrollHeight(){return Math.max(r.offsetHeight,this.clientHeight);},
  get clientWidth(){return document.scrollingElement.clientWidth;},
  get clientHeight(){return document.scrollingElement.clientHeight;},
};
