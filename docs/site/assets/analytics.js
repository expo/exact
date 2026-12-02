(() => {
  const MEASUREMENT_ID = 'G-L6GVXZ5W6J';
  const PRODUCTION_HOST = 'exact.expo.dev';
  const TITLE_WAIT_MS = 1000;

  if (location.hostname !== PRODUCTION_HOST) return;
  if (navigator.globalPrivacyControl === true || navigator.doNotTrack === '1' || window.doNotTrack === '1') return;

  window.dataLayer = window.dataLayer || [];
  window.gtag = window.gtag || function gtag() { window.dataLayer.push(arguments); };
  window.gtag('js', new Date());
  window.gtag('config', MEASUREMENT_ID, { transport_type: 'beacon', anonymize_ip: true });
  const script = document.createElement('script');
  script.async = true;
  script.src = `https://www.googletagmanager.com/gtag/js?id=${MEASUREMENT_ID}`;
  document.head.appendChild(script);

  let currentPage = location.pathname + location.search;
  let finishPageView = () => {};

  function reportPageView() {
    const page = location.pathname + location.search;
    if (page === currentPage) return;
    currentPage = page;
    finishPageView();
    const pageLocation = location.href;
    const titleBefore = document.title;
    let finished = false;
    const finish = () => {
      if (finished) return;
      finished = true;
      clearTimeout(timeout);
      titleChanges.disconnect();
      window.gtag('event', 'page_view', { page_location: pageLocation, page_title: document.title });
    };
    const titleChanges = new MutationObserver(() => {
      if (document.title !== titleBefore) finish();
    });
    titleChanges.observe(document.head, { childList: true, subtree: true, characterData: true });
    const timeout = setTimeout(finish, TITLE_WAIT_MS);
    finishPageView = finish;
  }

  for (const method of ['pushState', 'replaceState']) {
    const original = history[method];
    history[method] = function (...args) {
      const result = original.apply(this, args);
      reportPageView();
      return result;
    };
  }
  addEventListener('popstate', reportPageView);

  const linkText = control => control.getAttribute('aria-label') ?? control.innerText.trim().split('\n')[0];
  const homeSection = control =>
    control.closest('[data-home-section]')?.dataset.homeSection ?? control.closest('header, main, footer')?.localName ?? 'sidebar';

  document.addEventListener('click', event => {
    const control = event.target instanceof Element ? event.target.closest('a[href], button') : null;
    if (!control) return;
    const vote = /^helpful-(yes|no)/.exec(control.dataset.testid ?? '')?.[1];
    if (vote) {
      window.gtag('event', vote === 'yes' ? 'page_vote_up' : 'page_vote_down', {
        event_category: 'Page vote',
        value: location.pathname,
        non_interaction: true,
        anonymize_ip: true,
      });
      return;
    }
    if (location.pathname !== '/') return;
    const params = { section: homeSection(control), link_text: linkText(control) };
    window.gtag('event', 'home_click', control instanceof HTMLAnchorElement ? { ...params, link_url: control.href } : params);
  }, true);

  const viewed = new Set();
  let viewedPath = location.pathname;
  const sectionViews = new IntersectionObserver(entries => {
    for (const entry of entries) {
      const section = entry.target.dataset.homeSection;
      if (!entry.isIntersecting || !section || location.pathname !== '/') continue;
      sectionViews.unobserve(entry.target);
      if (viewed.has(section)) continue;
      viewed.add(section);
      window.gtag('event', 'home_section_view', { section });
    }
  }, { rootMargin: '-25% 0px' });

  function watchSections() {
    if (location.pathname !== viewedPath) {
      viewedPath = location.pathname;
      viewed.clear();
    }
    if (location.pathname !== '/') return;
    for (const section of document.querySelectorAll('[data-home-section]')) sectionViews.observe(section);
  }

  new MutationObserver(watchSections).observe(document.documentElement, { childList: true, subtree: true });
  watchSections();
})();
