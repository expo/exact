// Only a gallery served by exact dev gets a nonce. It belongs to the open document.
(()=>{
  const listeners=new WeakMap();
  function listen(node,off){
    if(!listeners.has(node))listeners.set(node,[]);
    listeners.get(node).push(off);
  }
  // Detaching even an ancestor destroys the browsing context of a preview. Leave just
  // those paths for the next build's first patch. The preview module owns the frames
  // and replaces one itself if its address or sandbox changes.
  const previewRows=parent=>[...parent.children].flatMap(node=>{
    if(!node.matches('exact-preview')&&!node.querySelector('exact-preview'))return [];
    return [{key:node.dataset.k,tag:node.localName,attrs:{},children:previewRows(node)}];
  });
  function reopen(body,next,queue,held){
    // A kept frame can send a message before the new build listens. The new boot replays only
    // `load`. `_hears` tells the preview module that the page listens, so it stays.
    const kept=[],keep=event=>kept.push([event.target,new MessageEvent('message',event)]);
    const reset=node=>{
      for(const off of listeners.get(node)??[])off();
      listeners.delete(node);
      for(const key of Object.keys(node))if(key.startsWith('_')&&key!=='_hears')delete node[key];
      if(node.localName==='exact-preview')node.addEventListener('message',keep);
      for(const child of node.children)reset(child);
    };
    reset(body);
    delete body.exactLive;
    delete body.exactViews;
    for(const attr of [...body.attributes])body.removeAttribute(attr.name);
    for(const attr of next.attributes)body.setAttribute(attr.name,attr.value);
    if(!body.firstElementChild){
      body.replaceChildren(...next.childNodes);
      return;
    }
    const match=(parent,rows)=>{
      const keys=new Map(rows.map(row=>[row.key,row]));
      for(const node of [...parent.children]){
        const row=keys.get(node.dataset.k);
        if(row?.tag!==node.localName){node.remove();continue;}
        for(const {name}of [...node.attributes])
          if(name!=='data-k'&&!Object.hasOwn(row.attrs,name))node.removeAttribute(name);
        match(node,row.children??[]);
      }
    };
    held.adopt=rows=>{
      match(body,rows);
      for(const node of body.querySelectorAll('exact-preview'))node.removeEventListener('message',keep);
      // The microtask runs once the turn has attached the actions and replayed `load`.
      queueMicrotask(()=>{for(const [node,event]of kept.splice(0))node.dispatchEvent(event);});
    };
    body.append(...queue);
  }

  // The next document has its own script hashes. Only its verified inline code may use our nonce.
  const digest=async text=>{
    const bytes=await crypto.subtle.digest('SHA-256',new TextEncoder().encode(text));
    return "'sha256-"+btoa(String.fromCharCode(...new Uint8Array(bytes)))+"'";
  };
  const region=/^\/regions\/([\w-]{43})\.js$/;
  // Keep the import bindings. Browsers need not accept a second map, so give each new
  // region its published integrity on a module script before the first import of that URL.
  function mapOf(list){
    const maps=list.filter(([node])=>node.type==='importmap');
    if(maps.length!==1)return;
    const [script]=maps[0],map=JSON.parse(script.text),entries=new Map();
    for(const [path,value]of Object.entries(map.integrity??{})){
      const hash=region.exec(path)?.[1];
      if(hash&&value==='sha256-'+hash){
        entries.set(path,value);
        delete map.integrity[path];
      }
    }
    return {row:maps[0],bindings:JSON.stringify(map),entries};
  }
  function verify(path,integrity){
    return new Promise((resolve,reject)=>{
      const script=document.createElement('script');
      script.type='module';
      script.src=path;
      script.integrity=integrity;
      script.onload=()=>{script.remove();resolve();};
      script.onerror=()=>{script.remove();reject(Error('Could not verify '+path));};
      document.head.append(script);
    });
  }

  async function check(header,head,list,queue){
    if(!crypto.subtle||queue.some(script=>script.hasAttribute('src')))return;
    const hashes=header.split(';')[0].split(' '),inline=[...queue];
    const before=mapOf(head),after=mapOf(list);
    if(before&&after&&before.bindings===after.bindings){
      inline.push(after.row[0]);
      list[list.indexOf(after.row)]=before.row;
    }
    const actual=await Promise.all(inline.map(script=>digest(script.text)));
    if(actual.every(hash=>hashes.includes(hash)))return {before:before?.entries,after:after?.entries};
  }

  async function preload({before,after},main,revision,paths){
    if(!('integrity' in document.createElement('script')))return false;
    const modules=new Set(Object.entries(paths).filter(([name])=>name!=='$sites').map(([,path])=>'/'+path));
    if(!after?.has(main)||!before||!modules.size)return false;
    for(const path of modules)if(!after.has(path))return false;
    const opening=[verify(main+'#'+revision,after.get(main))];
    for(const path of modules)if(!before.has(path))opening.push(verify(path,after.get(path)));
    await Promise.all(opening);
    return true;
  }
  return {check,preload,listen,previewRows,reopen};
})()
