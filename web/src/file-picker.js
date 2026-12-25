/*login{*//*}else{*/let pickerHost;
/*}login*/function fileChange(handler, read/*input{*/ = ({target, type}) => {
  const files = structuredClone(target.files);
  // The browser fires input then change. A listener added during input runs
  // after any bound change action has read the files and cleared the picker.
  const clear = () => target.value &&= '';
  if (type === 'input') target.addEventListener('change', clear, {once: true});
  else clear();
  return {target, files};
}/*}else{*//*}input*/) {
  return async function (event) {
    event.stopPropagation();
    const data = read(event), node = data.target, key = node._k ?? node.dataset.k;
    /*login{*/if (accountHold) return;
    const gen = accountGen, host = await $modReady;
    if (gen !== accountGen) return;
    const app = await host.dataSources();
    if (gen !== accountGen) return;/*}else{*/const app = pickerHost ??= await (await $modReady).dataSources();/*}login*/
    if (!node.isConnected || node._retired || !r.contains(node) || (node._k ?? node.dataset.k) !== key) return;
    if (!app.pickFiles) throw Error('Provide pickFiles on app-sources');
    /*drag{*/let picked;
    try { picked = app.pickFiles(data.files); }
    catch (error) {
      // Nothing was dropped, so the target must not stay marked.
      node._drag?.dragleave?.(data);
      throw error;
    }
    return handler.call(this, {...data, picked, stopPropagation() {}});/*}else{*/return handler.call(this, {...data, picked: app.pickFiles(data.files), stopPropagation() {}});/*}drag*/
  };
}
/*paste{*/function filePaste(handler) {
  // Text must reach the action before the field, which cannot wait for the module.
  const take = fileChange(handler, event => event);
  return function (event) { return (event.files.length ? take : handler).call(this, event); };
}
/*}else{*//*}paste*/
