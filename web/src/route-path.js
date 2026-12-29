function routePath(node){const path=[];for(;node&&node!==r;node=node.parentElement){const k=node.getAttribute("data-k");if(!k)return [];path.push(k);}return path.reverse();}
