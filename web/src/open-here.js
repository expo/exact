// `openURL(url, target="_self")`. It opens no window, so it needs no recent press.
function openHere([raw/*answer{*/,id/*}else{*//*}answer*/]/*answer{*/,key/*}else{*//*}answer*/){
  /*answer{*/let value='opened';
  /*}else{*//*}answer*/try{
    /*address*/
    location.assign(url.href);
  }catch{
    /*answer{*/value='failed';
    /*}else{*//*}answer*/console.warn('openURL did nothing. Pass a whole http or https URL.');
  }
  /*answer{*/if(id!=null)focusById(id,key,node=>queueMicrotask(()=>{
    const event=new Event('change');
    Object.defineProperty(event,'target',{value:{value}});
    node.dispatchEvent(event);
  }));/*}else{*//*}answer*/
}
