(root, signal) => {
  const held = 'summary[data-exact-open]';
  const on = (type, run) => root.addEventListener(type, run, {capture: true, signal});
  // State opens and closes the disclosure, so the browser must not.
  on('click', event => {
    if (event.target.closest('summary,a,button,input,select,textarea')?.matches(held)) event.preventDefault();
  });
  // A search in the page or a link to a fragment opens it without a click. The action decides.
  on('toggle', ({target}) => {
    const summary = target.firstElementChild;
    const open = () => summary.dataset.exactOpen === 'true';
    if (!summary?.matches(held) || open() === target.open) return;
    summary.click();
    target.open = open();
  });
}
