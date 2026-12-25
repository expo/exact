function readSocket(entry,spec,signal,current,publish,arm){
  return new Promise((resolve,reject)=>{
    const {resource,request}=entry;
    const protocol=new Headers(request.headers).get('Sec-WebSocket-Protocol');
    const socket=new WebSocket(request.url,protocol?[protocol]:[]);
    signal.addEventListener('abort',()=>{
      socket.onopen=socket.onmessage=socket.onerror=socket.onclose=null;
      socket.close(1000);
      reject(signal.reason);
    },{once:true});
    function receive(body){
      if(!current()||signal.aborted)return;
      try{
        body();
        if(current())arm();
      }catch(error){reject(error);}
    }
    socket.onopen=()=>receive(()=>{if(spec.open)publish(spec.open);});
    socket.onmessage=({data})=>receive(()=>{
      if(typeof data!=='string')throw Error('Binary WebSocket message');
      if(data.length>65536||new TextEncoder().encode(data).length>65536)throw Error('Event exceeds 64 KiB');
      const row=resources[resource],value=row.decode(JSON.parse(data));
      publish(()=>{
        row.value=value;
        row.pending=false;
        spec.event();
      });
    });
    socket.onerror=()=>reject(Error('WebSocket connection failed'));
    socket.onclose=event=>event.wasClean&&event.code===1000?resolve():reject(Error('WebSocket closed: '+event.code));
  });
}
