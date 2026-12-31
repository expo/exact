{
// Shows a picture that the browser cannot read once a decoder of the app has read it. The script runs
// before the page's images, so it hears every `error` first.
const root=/*root*/null,jobs=new WeakMap();
const unused=new FinalizationRegistry(url=>URL.revokeObjectURL(url));
const reason=error=>String(error?.message??error);
// A decoder has a worker of its own, which reads one picture at a time.
const decoders=/*decoders*/[].map(address=>{
  let worker,turn=Promise.resolve();
  const end=()=>{worker?.terminate();worker=null;};
  async function send(file,signal){
    signal.throwIfAborted();
    worker??=new Worker(new URL(address,/*base*/document.baseURI),{type:'module'});
    const events=new AbortController(),options={signal:events.signal};
    let data;
    try{
      data=await new Promise((done,fail)=>{
        const failed=event=>{
          event.preventDefault();
          fail(Error(event.message||address+' failed to answer'));
        };
        signal.addEventListener('abort',()=>fail(signal.reason),options);
        worker.addEventListener('error',failed,options);
        worker.addEventListener('messageerror',failed,options);
        worker.addEventListener('message',event=>done(event.data),options);
        worker.postMessage(file);
      });
    }catch(error){
      // An abandoned worker could answer the next picture with this one's pixels.
      end();
      throw error;
    }finally{
      events.abort();
    }
    if(data?.error!==undefined)throw Error(data.error);
    return data;
  }
  return {end,read(file,signal){
    const answer=turn.then(()=>send(file,signal));
    turn=answer.then(()=>{},()=>{});
    return answer;
  }};
});
async function download(address,signal){
  // The browser can keep the answer to the image's own request, which may lack the header that lets
  // a script read it.
  const reply=await fetch(address,{signal}).catch(()=>{
    signal.throwIfAborted();
    return fetch(address,{signal,cache:'reload'});
  });
  if(!reply.ok)throw Error('HTTP '+reply.status);
  const body=reply.body?.getReader(),parts=[];
  let size=0;
  for(let part;body&&!(part=await body.read()).done;){
    if((size+=part.value.length)>8388608){
      body.cancel();
      throw Error('the file is larger than 8 MiB');
    }
    parts.push(part.value);
  }
  if(!size)throw Error('the file is empty');
  const file=new Blob(parts),start=new Uint8Array(await file.slice(0,12).arrayBuffer());
  // JPEG, PNG, GIF, WebP, and text such as SVG or the HTML of an error page.
  if(/^(\xff\xd8|\x89PNG|GIF8|RIFF[^]{4}WEBP|\s*<)/.test(String.fromCharCode(...start)))throw Error('the file is damaged or no picture');
  return file;
}
async function show(image){
  const {src}=image,job=new AbortController(),signal=/*signal*/job.signal;
  jobs.set(image,job);
  // The page goes on waiting for the picture, as while the browser loads one.
  Object.defineProperty(image,'complete',{value:false,configurable:true});
  try{
    const file=await download(src,signal);
    let picture;
    for(const decoder of decoders)if(picture??=await decoder.read(file,signal))break;
    signal.throwIfAborted();
    if(!picture)throw Error('no decoder of the app reads this format');
    const url=URL.createObjectURL(picture.file);
    signal.addEventListener('abort',()=>URL.revokeObjectURL(url));
    unused.register(image,url);
    delete image.complete;
    // `src` stays what the app wrote. With widths, unlike with densities, the browser does not choose
    // it beside `srcset`, and a reduced picture has its original size.
    image.sizes=picture.original+'px';
    image.srcset=url+' '+picture.width+'w';
  }catch(error){
    if(jobs.get(image)!==job)return;
    delete image.complete;
    if(signal.aborted)return;
    console.error('exact: '+src.slice(0,200)+': '+reason(error));
    image.dispatchEvent(new Event('error'));
  }
}
function failed(event){
  const image=event.target;
  if(!event.isTrusted||image.localName!=='img'||!image.getAttribute('src')||image.srcset)return;
  event.stopImmediatePropagation();
  show(image);
}
root.addEventListener('error',failed,true);
const sources=new MutationObserver(records=>{
  for(const {target} of records){
    if(!jobs.has(target))continue;
    jobs.get(target).abort();
    jobs.delete(target);
    delete target.complete;
    if(!target.srcset)continue;
    target.removeAttribute('sizes');
    // Chromium would give the next picture the density of this one if no `1x` came between them.
    if(target.getAttribute('src'))target.srcset=target.src+' 1x';
    target.removeAttribute('srcset');
  }
});
sources.observe(root,{subtree:true,attributeFilter:['src']});
/*added*/
}
