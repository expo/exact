let pickerHost;
function withPicker(deliver) {
  if (pickerHost) return deliver(pickerHost);
  return $modReady.then(host => host.dataSources()).then(app => {
    pickerHost = app;
    return deliver(app);
  });
}
function fileChange(handler) {
  return function (event) {
    event.stopPropagation();
    const input = event.target, files = input.files, key = input._k ?? input.dataset.k;
    return withPicker(app => {
      if (!input.isConnected || !r.contains(input) || (input._k ?? input.dataset.k) !== key) return;
      const picked = app.pickFiles(files);
      return handler.call(this, {target: input, picked, stopPropagation() {}});
    });
  };
}
// The browser empties a drop's DataTransfer once the event returns, so read it first.
function fileDrop(handler) {
  return function (event) {
    const node = event.currentTarget, box = node.getBoundingClientRect(), transfer = event.dataTransfer;
    const files = Array.from(transfer?.files ?? []), types = Array.from(transfer?.types ?? []);
    const {clientX, clientY, shiftKey, ctrlKey, altKey, metaKey} = event;
    const offsetX = clientX - box.left - node.clientLeft, offsetY = clientY - box.top - node.clientTop;
    return withPicker(app => {
      if (!node.isConnected || !r.contains(node)) return;
      const picked = app.pickFiles(files);
      return handler.call(this, {target: node, offsetX, offsetY, clientX, clientY, shiftKey, ctrlKey, altKey, metaKey, types, picked, stopPropagation() {}});
    });
  };
}
