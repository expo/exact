// Failed masks stay transparent on reconnect until the browser resolves them again.
function retryMasks() {
  for (const icon of r.querySelectorAll('svg[data-symbol][mask^="url(/"]')) {
    const mask = icon.getAttribute('mask');
    icon.removeAttribute('mask');
    icon.setAttribute('mask', mask);
  }
}
addEventListener('online', retryMasks);
r.addEventListener('exact-retire', () => removeEventListener('online', retryMasks), {once:true});
