function readDrop(event, node = event.currentTarget) {
  // Capture the files while the browser still allows access to the transfer.
  const box = node.getBoundingClientRect();
  const {clientX, clientY, shiftKey, ctrlKey, altKey, metaKey, dataTransfer} = event;
  return {
    target: node, files: Array.from(dataTransfer.files), types: Array.from(dataTransfer.types),
    offsetX: clientX - box.left - node.clientLeft, offsetY: clientY - box.top - node.clientTop,
    clientX, clientY, shiftKey, ctrlKey, altKey, metaKey, picked: [], stopPropagation() {},
  };
}
