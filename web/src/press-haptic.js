(root, signal) => {
  root.addEventListener('pointerdown', event => {
    if (event.button !== 0 || !event.isPrimary) return;
    const instance = event.composedPath().find(node => node.hasAttribute?.('data-exact-inst'));
    if (instance && instance !== root) return;
    const target = event.target;
    const owner = target.closest?.('button,a,input,select,textarea,summary,[data-exact-press-owner],[data-exact-press-haptic]');
    if (!owner?.hasAttribute('data-exact-press-haptic') || !root.contains(owner) ||
        target.closest(':disabled,[disabled],[inert],[aria-disabled="true"]')) return;
    hapticCue(getComputedStyle(owner).getPropertyValue('--exact-press-haptic').trim());
  }, {capture: true, signal});
}
