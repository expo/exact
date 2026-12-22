(root, signal, links) => {
  let press;
  const options = {capture: true, signal};
  const allowLink = links?.(root, signal);
  const controlAt = node => {
    const control = node?.closest?.(links ? 'button,[data-exact-inline-link]' : 'button');
    return control && root.contains(control) ? control : null;
  };
  const owner = control => control && (control._pressToken ??= {});
  function hit(event, x = event.clientX, y = event.clientY) {
    const control = controlAt(event.target);
    if (!control || control.matches(':disabled') || control.closest('[inert],[aria-disabled=true]')) return;
    // Touch targeting can snap to a nearby control. Pointer capture can
    // deliver an up to a control even when another element covers it.
    const surface = root.getRootNode();
    if (controlAt(surface.elementFromPoint(x, y)) !== control) return;
    const token = owner(control);
    if (!(event.timeStamp < token.enabled)) return token;
  }
  root.addEventListener('pointerdown', event => {
    if (event.isTrusted && event.isPrimary && event.button === 0)
      press = {id: event.pointerId, target: hit(event), owner: owner(controlAt(event.target)), x: event.clientX, y: event.clientY};
  }, options);
  root.addEventListener('pointerup', event => {
    if (event.isTrusted && press?.id === event.pointerId && press.target && hit(event) === press.target)
      press.up = {x: event.clientX, y: event.clientY};
  }, options);
  const cancelPress = () => { if (press) press = {}; };
  (root.ownerDocument ?? root).defaultView?.addEventListener('blur', cancelPress, {signal});
  root.addEventListener('pointercancel', event => {
    if (event.isTrusted && press?.id === event.pointerId) cancelPress();
  }, options);
  // A touch can deliver mousedown to a new button after the view changes.
  root.addEventListener('mousedown', event => {
    if (!event.isTrusted || event.button !== 0 || !press) return;
    const control = controlAt(event.target);
    if (control && (owner(control) !== press.owner || hit(event) !== press.target)) event.preventDefault();
  }, options);
  root.addEventListener('click', event => {
    if (!event.isTrusted || !event.detail) return;
    const control = controlAt(event.target);
    const accepted = press?.up && (event.pointerId == null || event.pointerId === press.id)
      && hit(event, press.up.x, press.up.y) === press.target
      && (!control.hasAttribute("data-exact-inline-link") || allowLink?.(event, control, press));
    press = null;
    if (!control) return;
    const repeated = event.detail > 1 && (control.hasAttribute('aria-pressed') || control.dataset.destructive === 'true');
    if (!accepted || repeated) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  }, options);
}
