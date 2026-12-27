/*login{*//*}else{*/let pickerHost;
/*}login*/function fileChange(handler, read/*input{*/ = ({target, type}) => {
  // Clearing the picker empties its FileList.
  const files = Array.from(target.files);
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
    const app = await host.dataSources();/*}else{*/const app = pickerHost ??= await (await $modReady).dataSources();/*}login*/
    const gone = () => /*login{*/gen !== accountGen || /*}else{*//*}login*/!node.isConnected || node._retired || !r.contains(node) || (node._k ?? node.dataset.k) !== key;
    if (gone()) return;
    if (!app.pickFiles) throw Error('Provide pickFiles on app-sources');
    const picked = await app.pickFiles(data.files);
    if (gone()) return;
    if (!Array.isArray(picked)) throw Error('pickFiles must return an array');
    return handler.call(this, {...data, picked, stopPropagation() {}});
  };
}
/*drag{*/function fileDrop(handler) {
  return async function (event) {
    const data = readDrop(event);
    try {
      await fileChange(handler, () => data).call(this, event);
    } catch (error) {
      // The action did not hear the drop, so the target must not stay marked.
      data.target._drag?.dragleave?.(data);
      throw error;
    }
  };
}
/*}else{*//*}drag*//*paste{*/function filePaste(handler) {
  // Text must reach the action before the field, which cannot wait for the module.
  const take = fileChange(handler, event => event);
  return function (event) { return (event.files.length ? take : handler).call(this, event); };
}
/*}else{*//*}paste*/
