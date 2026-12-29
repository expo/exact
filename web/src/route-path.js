function routePath(n){const path=[];for(;n&&n!==r;n=n.parentElement){const key=n.dataset?.k;if(!key)return [];path.push(key);}return path.reverse();}
