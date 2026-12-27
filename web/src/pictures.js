// The addresses of the pictures that sources answered. A turn that commits revokes each address
// that no resource holds any more, and that of a reply that came too late.
const pictures=new Set();
function dropPictures(){
  if(!pictures.size)return;
  const held=new Set(resources.map(row=>row.value?.[0]));
  for(const src of pictures)if(!held.has(src)){pictures.delete(src);URL.revokeObjectURL(src);}
}
