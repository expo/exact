{
// Shows a picture that the browser cannot read once a decoder of the app has read it. The script runs
// before the page's images, so it hears every `error` first.
// The images of one address share a job, which has the largest picture that one of them needs.
const root=/*root*/null,shared=new Map(),jobs=new WeakMap(),told=new WeakSet();
// The jobs that have a picture and no image, the oldest first. An image can come back to its address.
const kept=new Set();
const reason=error=>String(error?.message??error);
const report=(address,error)=>console.error('exact: '+address.slice(0,200)+': '+reason(error));
// A decoder has a worker of its own, which reads one picture at a time.
const decoders=/*decoders*/[].map(address=>{
  let worker,/*embed{*/own,/*}else{*//*}embed*/turn=Promise.resolve();
  const end=()=>{worker?.terminate();worker=null;};
  /*embed{*/const free=()=>{end();URL.revokeObjectURL(own);};/*}else{*//*}embed*/
  function start(){
    /*embed{*/const url=new URL(address,import.meta.url);
    if(url.origin!==location.origin){
      // A browser starts no worker from another origin, but a worker of the page can import one.
      // WebKit can read this address after the constructor returns, so it stays until the app ends.
      own??=URL.createObjectURL(new Blob(['import '+JSON.stringify(url.href)],{type:'text/javascript'}));
      return new Worker(own,{type:'module'});
    }
    /*}else{*/const url=new URL(address,document.baseURI);
    /*}embed*/return new Worker(url,{type:'module'});
  }
  async function send(asked,signal){
    signal.throwIfAborted();
    worker??=start();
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
        worker.postMessage(asked);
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
  return {/*embed{*/free,/*}else{*//*}embed*/read(asked,signal){
    const answer=turn.then(()=>send(asked,signal));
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
// The size of the image's box in device pixels, without its padding.
function box(image){
  const {paddingLeft,paddingRight,paddingTop,paddingBottom}=getComputedStyle(image);
  return [image.clientWidth-parseFloat(paddingLeft)-parseFloat(paddingRight),
    image.clientHeight-parseFloat(paddingTop)-parseFloat(paddingBottom)].map(side=>Math.ceil(side*devicePixelRatio));
}
// Before the picture is there, a side that takes its size from it counts as 2048 pixels.
function place(image){
  const style=image.getAttribute('style'),side=2048/devicePixelRatio+'px';
  // Without its picture an inline image is text, which has no box.
  if(getComputedStyle(image).display==='inline')image.style.display='inline-block';
  image.style.contain='size';
  image.style.containIntrinsicSize=side+' '+side;
  const sides=box(image);
  if(style===null)image.removeAttribute('style');else image.setAttribute('style',style);
  return sides.map(side=>side>0?side:2048);
}
const whole=({width,height,natural})=>width===natural.width&&height===natural.height;
const images=job=>[...job.images].map(held=>held.deref()).filter(Boolean);
function drop([job,held]){
  job.images.delete(held);
  if(job.images.size)return;
  if(!job.picture||job.reads||job.gone)job.stop.abort();
  else keep(job);
}
// Keeps 32 MiB, or the newest picture alone if it is larger.
function keep(job){
  kept.add(job);
  let size=0;
  for(const {file,picture} of [...kept].reverse()){
    size+=picture.file.size+(file?.size??0);
    if(size>33554432&&kept.size>1)kept.values().next().value.stop.abort();
  }
}
const unused=new FinalizationRegistry(drop);
function leave(image){
  const [job,held]=jobs.get(image);
  jobs.delete(image);
  unused.unregister(held);
  boxes.unobserve(image);
  told.delete(image);
  delete image.complete;
  delete image.naturalHeight;
  drop([job,held]);
}
function put(image,{url,picture}){
  const {width,height,natural}=picture;
  delete image.complete;
  // `src` stays what the app wrote. With widths, unlike with densities, the browser does not choose
  // it beside `srcset`, and a reduced picture has its original size.
  image.sizes=natural.width+'px';
  image.srcset=url+' '+width+'w';
  // The browser scales both sides by one factor, and the decoder has rounded the height.
  if(width*natural.height!==height*natural.width)Object.defineProperty(image,'naturalHeight',{value:natural.height,configurable:true});
  if(!whole(picture)){
    // These pixels also change with the page's zoom. WebKit does not know them.
    try{boxes.observe(image,{box:'device-pixel-content-box'});}catch{boxes.observe(image);}
  }else boxes.unobserve(image);
}
async function decode(file,box,signal){
  let picture;
  for(const decoder of decoders)if(picture??=await decoder.read([file,box],signal))break;
  signal.throwIfAborted();
  if(!picture)throw Error('no decoder of the app reads this format');
  return picture;
}
async function read(job){
  const {signal}=job,known=job.picture;
  let url;
  job.reads=true;
  try{
    job.file??=await download(job.src,signal);
    const sides=images(job).map(known?box:place);
    const [width,height]=job.asked=[0,1].map(i=>Math.min(8192,Math.max(...sides.map(side=>side[i]),job.asked[i])));
    const picture=await decode(job.file,{width,height},signal);
    url=URL.createObjectURL(picture.file);
    if(known){
      // The images keep the smaller picture until the browser has this one.
      const next=new Image();
      next.src=url;
      await next.decode();
      signal.throwIfAborted();
    }
    const old=job.url;
    Object.assign(job,{url,picture});
    // The original pixels are there, so nothing asks for the file again.
    if(whole(picture))job.file=null;
    for(const image of images(job))put(image,job);
    URL.revokeObjectURL(old);
  }catch(error){
    // The job also ends when its last image leaves it below.
    const {aborted}=signal;
    if(url!==job.url)URL.revokeObjectURL(url);
    if(!aborted)report(/*sources{*/answers.get(job.src)??/*}else{*//*}sources*/job.src,error);
    // A larger picture that fails leaves the one that is there.
    if(!known)for(const image of images(job)){
      leave(image);
      if(!aborted)image.dispatchEvent(new Event('error'));
    }
  }
  job.reads=false;
  if(job.picture)images(job).forEach(grow);
}
// Asks for more pixels once a box has outgrown both the picture and what the decoder was asked for.
function grow(image){
  const [job]=jobs.get(image)??[];
  if(!job?.picture||job.reads||job.signal.aborted)return;
  const {width,height,natural}=job.picture,sides=box(image),fit=getComputedStyle(image).objectFit;
  const scales=[sides[0]/natural.width,sides[1]/natural.height];
  const scale=fit==='none'?devicePixelRatio:Math[fit==='contain'||fit==='scale-down'?'min':'max'](...scales);
  if(Math.min(width/natural.width,height/natural.height)<Math.min(1,scale)&&sides.some((side,i)=>Math.min(8192,side)>job.asked[i]))read(job);
}
const boxes=new ResizeObserver(entries=>{for(const {target} of entries)grow(target)});
function open(src){
  const stop=new AbortController(),signal=/*signal*/stop.signal,job={src,stop,signal,images:new Set(),asked:[0,0]};
  shared.set(src,job);
  signal.addEventListener('abort',()=>{
    kept.delete(job);
    if(shared.get(src)===job)shared.delete(src);
    URL.revokeObjectURL(job.url);
  });
  return job;
}
function show(image){
  const {src}=image,held=new WeakRef(image),job=shared.get(src)??open(src);
  kept.delete(job);
  job.images.add(held);
  jobs.set(image,[job,held]);
  unused.register(image,[job,held],held);
  if(job.picture)return put(image,job);
  // The page goes on waiting for the picture, as while the browser loads one.
  Object.defineProperty(image,'complete',{value:false,configurable:true});
  if(!job.reads)read(job);
}
function failed(event){
  const image=event.target;
  if(!event.isTrusted||image.localName!=='img'||!image.getAttribute('src')||image.srcset)return;
  event.stopImmediatePropagation();
  show(image);
}
// A larger picture is no second `load` for the app. It can also come before the first one was told.
function loaded(event){
  const image=event.target;
  if(!jobs.has(image))return;
  if(told.has(image))event.stopImmediatePropagation();
  told.add(image);
}
/*sources{*/
// The pictures that declared sources answered, by the address of the file that a resource holds. The
// session calls these two. What follows an address can be a secret, so the console does not get it.
const answers=new Map();
root._pictures={
  // The size of the original. An image then asks for the pixels of its box.
  async size(src,address,signal){
    answers.set(src,address=address.split(/[?#]/)[0]);
    try{
      const file=await download(src,signal),picture=await decode(file,{width:1,height:1},signal);
      if(whole(picture))keep(Object.assign(open(src),{picture,url:URL.createObjectURL(picture.file)}));
      const {width,height}=picture.natural;
      return {width,height};
    }catch(error){
      answers.delete(src);
      signal.throwIfAborted();
      report(address,error);
      throw Object.assign(Error(reason(error)),{kind:'Decode'});
    }
  },
  forget(src){
    const job=shared.get(src);
    answers.delete(src);
    if(!job)return;
    job.gone=true;
    for(const image of images(job))if(!image.isConnected)leave(image);
    if(!job.images.size)job.stop.abort();
  },
};
/*}else{*//*}sources*/root.addEventListener('error',failed,true);
root.addEventListener('load',loaded,true);
const sources=new MutationObserver(records=>{
  for(const {target} of records){
    if(!jobs.has(target))continue;
    leave(target);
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
