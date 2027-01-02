// Takes a save into the open page of `exact dev` (LLP 1243.001 D7). The first turn of the
// new build takes over the state of the last one. This script stands at the end of the head,
// before any script of the body, so that it can end what those scripts start.
(()=>{
  const {dataset,nonce}=document.currentScript,root=document.documentElement;
  let [revision,since]=dataset.exactDev.split(' ');
  const policy=/*policy*/;
  const ask=(what,query,init)=>fetch('/__exact_dev/'+what+'?'+query,{cache:'no-store',...init});

  // What the page's scripts started that runs until the page goes away, with the module that started
  // it or ''. A module that the next build still loads keeps what it started, and so does a script
  // of another origin or of a debugger. The functions that stand between are named `exactDev`.
  const later=window.setTimeout.bind(window);
  let running=[];
  function exactDevBegin(end,more){
    const stack=(Error().stack??'').split('\n').filter(line=>!line.includes('exactDev')).join('\n'),row={end,...more};
    if(gallery&&stack.includes(location.origin+'/exact-preview.'))return row;
    row.by=/\/(exact-app-modules\/[\w-]+|exact-modules\.\w+|exact-pkg\/(?:local\/)?[\w-]+(?:\/[0-9a-f]{12,})?|assets\/app\.\w+)/.exec(stack)?.[1]??'';
    if(stack.includes(location.origin+'/'))running.push(row);
    return row;
  }
  const forget=test=>{running=running.filter(row=>!test(row));};
  const lasting=target=>target===window||target===document||target===root||target===document.head
    ||target===window.visualViewport||target===window.navigation||target===document.fonts
    ||target===screen.orientation||target===navigator.serviceWorker||target===navigator.connection
    ||target instanceof MediaQueryList;
  const gallery=/*gallery*/;
  const events=EventTarget.prototype,{addEventListener:hear,removeEventListener:unhear}=events;
  const capture=options=>!!(typeof options==='object'?options?.capture:options);
  events.addEventListener=function exactDevHear(type,listener,options){
    const target=this??window;
    if(listener&&lasting(target))
      exactDevBegin(()=>unhear.call(target,type,listener,options),{target,type,listener,capture:capture(options)});
    else if(gallery&&listener&&target instanceof Element)
      gallery.listen(target,()=>unhear.call(target,type,listener,options));
    return hear.call(target,type,listener,options);
  };
  events.removeEventListener=function(type,listener,options){
    const target=this??window;
    forget(row=>row.listener===listener&&row.target===target&&row.type===type&&row.capture===capture(options));
    return unhear.call(target,type,listener,options);
  };
  for(const [start,stop,once]of [['setTimeout','clearTimeout',true],['setInterval','clearInterval'],
    ['requestAnimationFrame','cancelAnimationFrame',true],['requestIdleCallback','cancelIdleCallback',true]]){
    const run=window[start],cancel=window[stop];
    if(!run)continue;
    window[start]=function exactDevStart(task,...rest){
      if(typeof task!=='function')return run.call(window,task,...rest);
      const row=exactDevBegin(()=>cancel.call(window,row.id),{stop});
      row.id=run.call(window,function exactDevRun(...args){if(once)forget(other=>other===row);return task(...args);},...rest);
      return row.id;
    };
    window[stop]=id=>{forget(row=>row.stop===stop&&row.id===id);cancel.call(window,id);};
  }
  for(const [name,stop]of [['MutationObserver','disconnect'],['ResizeObserver','disconnect'],['IntersectionObserver','disconnect'],
    ['BroadcastChannel','close'],['WebSocket','close'],['EventSource','close'],['Worker','terminate']]){
    const Base=window[name];
    if(Base)window[name]=new Proxy(Base,{construct:function exactDevMake(...make){
      const made=Reflect.construct(...make),self=new WeakRef(made);
      exactDevBegin(()=>self.deref()?.[stop]());
      return made;
    }});
  }
  const endAll=gone=>{
    const own=running.filter(row=>!row.by||gone(row.by));
    const event=new PageTransitionEvent('pagehide',{persisted:false});
    for(const {target,type,listener}of own)if(target===window&&type==='pagehide')
      try{typeof listener==='function'?listener.call(window,event):listener.handleEvent(event);}catch(error){console.error(error);}
    return ()=>{for(const row of running.filter(row=>!row.by||gone(row.by)))row.end();running=running.filter(row=>row.by&&!gone(row.by));};
  };

  const isOwn=node=>node.nodeType===1&&node.hasAttribute('data-exact-dev');
  const text=node=>node.outerHTML??node.data;
  const rows=head=>[...head.childNodes].filter(node=>!isOwn(node)).map(node=>[node,text(node)]);
  const isTitle=node=>node.nodeName==='TITLE';
  let head=rows(document.head),title=document.title,attributes=[...root.attributes].map(a=>[a.name,a.value]);
  const runs=script=>!script.type||/^(module|(text|application)\/(java|ecma)script)$/.test(script.type);
  const scripts=list=>list.filter(([node])=>node.nodeName==='SCRIPT'&&(runs(node)||node.type==='importmap')).map(([,html])=>html).join('\n');
  // The published head replaces the last one. What a script added or a person's choice set stays.
  function takeHead(next,list){
    const old=new Map();
    for(const [node,html]of head)if(!isTitle(node))old.set(html,[...old.get(html)??[],node]);
    let after=null;
    const kept=list.filter(([node])=>!isTitle(node)).map(([node,html])=>{
      const live=old.get(html)?.shift()??document.importNode(node,true);
      if(!live.parentNode||after&&live.compareDocumentPosition(after)&4)after?after.after(live):document.head.prepend(live);
      after=live;
      return [live,html];
    });
    for(const nodes of old.values())for(const node of nodes)node.remove();
    head=kept;
    if(title===document.title)document.title=next.title;
    title=next.title;
    const were=new Map(attributes);
    attributes=[...next.documentElement.attributes].map(a=>[a.name,a.value]);
    for(const [name,value]of attributes)if(were.get(name)!==value)root.setAttribute(name,value);
    for(const [name]of were)if(!next.documentElement.hasAttribute(name))root.removeAttribute(name);
  }

  // What the browser holds for a person: focus, selection, scroll, typed text and open boxes.
  const field=node=>node.localName==='input'||node.localName==='textarea';
  const sign=node=>[node.localName,node.id,node.getAttribute('data-testid'),node.getAttribute('name'),node.getAttribute('type')].join();
  const words=node=>sign(node)+'\n'+(node.getAttribute('aria-label')??'')+'\n'+node.textContent.slice(0,80);
  const spot=(node,offset)=>node&&document.body.contains(node)
    ?node.nodeType===1?{box:node,offset}:{box:node.parentElement,at:[...node.parentElement.childNodes].indexOf(node),offset}:null;
  function look(body){
    const choice=getSelection(),active=document.activeElement;
    const range=choice.rangeCount&&!choice.isCollapsed?[spot(choice.anchorNode,choice.anchorOffset),spot(choice.focusNode,choice.focusOffset)]:null;
    const walk=node=>{
      const now={};
      if(node.scrollTop||node.scrollLeft)now.scroll=[node.scrollLeft,node.scrollTop];
      if(node===active&&node!==body)now.focus=true;
      if(field(node)){
        // The state of the app supplies the text of a field that it follows.
        if(node.model===undefined&&node.type!=='file'&&(node.value!==node.defaultValue||node.checked!==node.defaultChecked))now.value=[node.value,node.checked];
        try{if(node===active&&node.selectionStart!==null)now.caret=[node.selectionStart,node.selectionEnd,node.selectionDirection];}catch{}
      }
      if(node.localName==='details'||node.localName==='dialog')now.open=node.open&&(node.matches(':modal')?'modal':'open');
      if(node.popover&&node.matches(':popover-open'))now.open='popover';
      const kids=[...node.children].filter(kid=>kid.localName!=='script').map(walk);
      return {node,now,kids,sign:sign(node),words:words(node)};
    };
    return {tree:walk(body),range,page:[scrollX,scrollY]};
  }
  // Pairs the boxes of two pages: first those that say the same, then the others in between by kind.
  function pair(old,node,found){
    found.set(old.node,[node,old.now]);
    const a=old.kids,b=[...node.children].filter(kid=>kid.localName!=='script');
    const signs=b.map(sign),said=b.map(words),match=new Array(a.length).fill(-1);
    let start=0,end=0;
    while(start<a.length&&start<b.length&&a[start].words===said[start])match[start]=start++;
    while(end<a.length-start&&end<b.length-start&&a[a.length-1-end].words===said[b.length-1-end]){match[a.length-1-end]=b.length-1-end;end++;}
    const fill=(from,to,low,high)=>{for(let i=from,j=low;i<to;i++){const at=signs.indexOf(a[i].sign,j);if(at>=0&&at<high){match[i]=at;j=at+1;}}};
    let from=start,low=start;
    for(let i=start;i<a.length-end;i++){
      const at=said.indexOf(a[i].words,low);
      if(at<0||at>=b.length-end)continue;
      match[i]=at;fill(from,i,low,at);from=i+1;low=at+1;
    }
    fill(from,a.length-end,low,b.length-end);
    match.forEach((at,i)=>{if(at>=0)pair(a[i],b[at],found);});
    return found;
  }
  function restore({tree,range,page},body){
    const place=pair(tree,body,new Map()),found=[...place.values()];
    const each=(key,run)=>{for(const [node,now]of found)if(now[key])try{run(node,now[key]);}catch(error){console.error(error);}};
    each('open',(node,how)=>{
      if(how==='popover')node.popover&&!node.matches(':popover-open')&&node.showPopover();
      else if(!node.open)how==='modal'?node.showModal():node.localName==='dialog'?node.show():node.open=true;
    });
    each('value',(node,[value,checked])=>{if(node.model===undefined){node.value=value;node.checked=checked;}});
    const scroll=()=>{
      each('scroll',(node,[left,top])=>node.scrollTo({left,top,behavior:'instant'}));
      scrollTo({left:page[0],top:page[1],behavior:'instant'});
    };
    each('focus',node=>node.focus({preventScroll:true}));
    each('caret',(node,[from,to,way])=>node.setSelectionRange(from,to,way));
    const point=where=>{
      const box=where&&place.get(where.box)?.[0];
      const node=where?.at===undefined?box:box?.childNodes[where.at];
      return node&&where.offset<=(node.length??node.childNodes.length)?[node,where.offset]:null;
    };
    const ends=range?.map(point);
    if(ends?.every(Boolean))getSelection().setBaseAndExtent(...ends[0],...ends[1]);
    scroll();
    // A long list makes its rows once it has been laid out, and WebKit reveals a selection late.
    requestAnimationFrame(()=>{scroll();requestAnimationFrame(scroll);});
  }

  const csp=list=>list.filter(([node])=>node.httpEquiv?.toLowerCase()==='content-security-policy').map(([,html])=>html).join('\n');
  // A save may change the inline scripts, but never the other sources or directives.
  const rule=header=>header?.replace(/^script-src [^;]+/,sources=>sources.replace(/ '(?:sha256|nonce)-[\w+\/=]+'/g,''));
  const pause=ms=>new Promise(done=>later(done,ms));
  const needs=source=>/const exactNeeds=("(?:[^"\\]|\\.)*")/.exec(source)?.[1];
  const isError=body=>body.hasAttribute('data-exact-error');
  // Returns the reason if the page has to reload.
  async function take(){
    const old=document.body,page=old.exactLive;
    if(isError(old))return 'repair';
    if(!page)return 'apart';
    for(let wait=0;page.busy()&&wait<100;wait++)await pause(50);
    const reply=await fetch(location.href,{cache:'no-store'});
    const next=new DOMParser().parseFromString(await reply.text(),'text/html');
    if(isError(next.body))return 'failed';
    if(!reply.ok||reply.redirected)return 'refused';
    const own=next.querySelector('script[data-exact-dev]');
    const [then,from]=own?.dataset.exactDev.split(' ')??[];
    const run=name=>name.slice(0,name.lastIndexOf('-')),count=name=>+name.slice(name.lastIndexOf('-')+1);
    if(!then||run(then)!==run(revision)||count(revision)<+from)return 'asked';
    const header=reply.headers.get('Content-Security-Policy'),list=rows(next.head);
    if(rule(header)!==rule(policy)||csp(list)!==csp(head))return 'policy';
    if(policy!==null&&(!gallery||!nonce))return 'inline';
    const queue=[...next.body.querySelectorAll('script')].filter(runs);
    if(queue.some(script=>script.type==='module'))return 'module';
    const regions=await gallery?.check(header,head,list,queue);
    if(gallery&&!regions)return 'integrity';
    if(scripts(list)!==scripts(head))return 'head';
    const load=async path=>{
      const file=await fetch(path);
      if(!file.ok)throw Error('Could not load '+path);
      return file.text();
    };
    const code=await Promise.all(queue.map(script=>script.src?load(script.getAttribute('src')):script.text));
    // The modules that the new page opens with. They load now, so that it starts at once. The runtime
    // module holds the views that its page has loaded, so each page takes one of its own.
    const table=(name,end)=>code.map(text=>new RegExp('const '+name+'=('+end+');').exec(text)?.[1]).find(Boolean);
    const runtime=table('regionContinuation','"[^"]*"'),paths=JSON.parse(table('regionPaths','\\{.*?\\}')??'{}');
    const opening=Object.keys(old.exactViews?.loads??{}).flatMap(name=>paths[name]??[]);
    if(runtime){
      const own=JSON.stringify(JSON.parse(runtime)+'#'+then);
      opening.push(JSON.parse(own));
      code.forEach((text,i)=>{code[i]=text.replace('const regionContinuation='+runtime,()=>'const regionContinuation='+own);});
    }
    if(gallery&&!runtime&&(regions.after?.size||opening.length))return 'integrity';
    if(gallery&&runtime){
      try{
        if(!await gallery.preload(regions,'/'+JSON.parse(runtime),then,paths))return 'integrity';
      }catch{return 'integrity';}
    }
    const files=await Promise.all(opening.map(async path=>{await import('/'+path);return load('/'+path);}));
    const published=[...code,...files].join('\n'),want=needs(published);
    if(!want)return 'apart';
    if(JSON.parse(want)!==page.needs)return 'needs';

    // No frame is drawn between here and the end of the new build's first turn.
    const held=page.hold(),seen=look(old);
    const finish=endAll(by=>/^(exact-app-modules|exact-pkg|assets)\//.test(by)&&!published.includes(by));
    page.leave(gallery?.previewRows(old));
    finish();
    takeHead(next,list);
    const body=gallery?old:document.adoptNode(next.body);
    if(gallery)gallery.reopen(body,next.body,queue,held);
    else old.replaceWith(body);
    body.exactHeld=held;
    queue.forEach((script,i)=>{
      if(!script.isConnected)return;
      const copy=document.createElement('script');
      for(const {name,value}of script.attributes)if(name!=='src'&&name!=='integrity')copy.setAttribute(name,value);
      if(gallery)copy.nonce=nonce;
      copy.text=code[i];
      script.replaceWith(copy);
    });
    // A page can start in a later task, or when its modules have answered.
    for(let wait=0;!body.exactLive?.opened&&wait<500;wait++)await pause(10);
    if(!body.exactLive?.opened)return 'turn';
    restore(seen,body);
    revision=then;
  }

  // A page that has not asked for a changed view takes the view's new address and stays.
  async function views(){
    const page=document.body.exactViews;
    const reply=page&&await ask('views',revision);
    const next=reply?.ok&&await reply.json();
    if(!next||Object.keys(next.paths).some(name=>name in page.loads&&next.paths[name]!==page.paths[name]))return false;
    // New modules of a gallery need the integrity entries in the saved page.
    if(gallery&&Object.keys(next.paths).some(name=>name!=='$sites'&&next.paths[name]!==page.paths[name]))return false;
    page.take(next.paths);
    revision=next.revision;
    return true;
  }
  // What the check found in the parts that this page leaves out. It stands beside the body, which an
  // edit replaces, and the app's styles do not reach it.
  let check=0,notice,name;
  function mark(){
    if(!notice||notice.dataset.exactFindings===revision)return;
    notice.dataset.exactFindings=revision;
    name.textContent='Errors in parts that this page leaves out ('+revision+')';
  }
  function show(id,text){
    check=id;
    notice?.remove();
    notice=null;
    if(!id)return;
    notice=document.createElement('div');
    notice.style.cssText='all:initial!important;position:fixed!important;inset:auto 0 0!important;z-index:2147483647!important';
    const box=document.createElement('section'),list=document.createElement('pre'),hide=document.createElement('button');
    box.style.cssText='box-sizing:border-box;max-height:40vh;overflow:auto;padding:12px 16px;background:#161618;color:#f5f5f7;border-top:2px solid #ff6961;font:12px/1.45 ui-monospace,monospace';
    name=document.createElement('strong');
    mark();
    list.style.cssText='margin:8px 0 0;white-space:pre-wrap;font:inherit';
    list.textContent=text;
    hide.type='button';
    hide.textContent='Hide';
    hide.style.cssText='float:right;font:inherit';
    hide.onclick=()=>notice.remove();
    box.setAttribute('role','status');
    box.append(hide,name,list);
    notice.attachShadow({mode:'open'}).append(box);
    root.append(notice);
  }
  // A page that takes the new texts cancels the event.
  const texts=tag=>!dispatchEvent(new CustomEvent('exact-texts',{detail:tag,cancelable:true}));
  async function watch(){
    try{
      const {hidden}=document;
      const reply=await ask('version',revision+'&check='+check+'&texts'+(hidden?'&hidden':''));
      if(reply.ok){
        const [line,id,...found]=(await reply.text()).split('\n'),[next,tag]=line.split(' ');
        if(next!==revision){
          if(tag&&texts(tag))revision=next;
          else if(tag||!await views()){
            let why;
            try{why=await take();}catch(error){console.error(error);why='script';}
            if(why){
              await ask('reload',why).catch(()=>{});
              return location.reload();
            }
          }
        }
        // The page can have taken a newer build than the one that this answer is about.
        if(revision===next)id?show(+id,found.join('\n')):mark();
        if(!hidden)return void watch();
      }
    }catch{}
    later(watch,400);
  }
  document.readyState==='loading'?hear.call(document,'DOMContentLoaded',watch):watch();
})();
