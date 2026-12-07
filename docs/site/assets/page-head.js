(() => {
  const head = document.head;
  const markdownLink = () => head.querySelector('link[rel="alternate"][type="text/markdown"]');
  const jsonLdScript = () => head.querySelector('script[type="application/ld+json"]');
  const existingOrNew = (found, tagName, attributes) => found ?? head.appendChild(Object.assign(document.createElement(tagName), attributes));
  let shownPath = location.pathname;

  function show(tags) {
    if (!tags) {
      markdownLink()?.remove();
      jsonLdScript()?.remove();
      return;
    }
    existingOrNew(markdownLink(), 'link', { rel: 'alternate', type: 'text/markdown' }).setAttribute('href', tags.markdown);
    existingOrNew(jsonLdScript(), 'script', { type: 'application/ld+json' }).textContent = tags.jsonLd;
  }

  async function followPath() {
    const path = location.pathname;
    if (path === shownPath) return;
    shownPath = path;
    const tags = await fetch(`/assets/head${path === '/' ? '/index' : path}.json`)
      .then(response => (response.ok ? response.json() : null))
      .catch(() => null);
    if (location.pathname === path) show(tags);
  }

  new MutationObserver(followPath).observe(head, { childList: true, subtree: true, attributes: true, characterData: true });
})();
