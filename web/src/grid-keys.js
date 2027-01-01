function rows(p){
    const all=[];
    const lines=[...p.querySelectorAll('[role=row],tr')].filter(r=>group(r)===p).map(r=>{
        let next=1;
        const start=all.length;
        const cells=[...r.querySelectorAll(rules.grid.selector)].filter(c=>c.closest('[role=row],tr')===r).map(c=>{
            const col=+c.ariaColIndex||next,held=inside(c,p);
            next=col+(c.colSpan||1);
            const stops=c.matches(widgets)||!held.length?[c,...held]:held;
            for(const stop of stops)all.push(stop);
            return {col,end:next,stops};
        });
        return {start,end:all.length,cells};
    });
    return {lines,all};
}
function around({lines,all},n,take){
    const i=all.indexOf(n);
    if(i<0)return;
    const r=lines.findIndex(row=>i<row.end),{start,end,cells}=lines[r];
    function column(step){
        const {col,stops}=cells.find(cell=>cell.stops.includes(n)),k=stops.indexOf(n);
        for(let j=r+step;lines[j];j+=step){
            const held=lines[j].cells.find(cell=>cell.col<=col&&col<cell.end)?.stops;
            const stop=held?.[k]??held?.[0];
            if(stop&&take(stop))return stop;
        }
    }
    return {row:()=>all.slice(start,end),left:()=>all.slice(start,i).findLast(take),
        right:()=>all.slice(i+1,end).find(take),up:()=>column(-1),down:()=>column(1)};
}
function beside(grid,n,kept){
    const at=around(grid,n,kept);
    return at&&(at.right()||at.left()||at.down()||at.up());
}
function reach(p,n,i,whole){
    const grid=state.get(p)?.grid||rows(p),at=around(grid,n,eligible);
    if(!at)return;
    if(i>3){
        const stops=whole?grid.all:at.row();
        return i<5?stops.find(eligible):stops.findLast(eligible);
    }
    if(i%2)return i<2===(getComputedStyle(p).direction==='rtl')?at.right():at.left();
    return i?at.down():at.up();
}
function moved(p,n){
    const at=p?.role==='grid'&&state.get(p);
    if(!at||!at.all.includes(n))return;
    if(at.stop)at.stop.tabIndex=-1;
    n.tabIndex=0;
    at.stop=n;
    return true;
}
const settled=(p,{target:n,attributeName:a,addedNodes,removedNodes})=>a==='tabindex'?
    n.tabIndex===(state.get(p)?.stop===n?0:-1):
    !a&&[...addedNodes,...removedNodes].every(n=>n.nodeType===3);
