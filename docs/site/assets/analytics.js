(() => {
  const MEASUREMENT_ID = 'G-L6GVXZ5W6J';
  const DATAGRAIL_CUSTOMER_ID = '1670e563-5fad-498c-829e-6e1ec0d72dc7';
  const PRODUCTION_HOST = 'exact.expo.dev';
  const PRODUCTION_CONTAINER_ID = '4eb52ba0-0d2c-4c0c-b086-eb6c1a64a189';
  const STAGING_CONTAINER_ID = 'a7095413-bb49-40c3-a291-2b78cd6ebb8f';
  const PERFORMANCE_CATEGORY = 'dg-category-performance';
  const QUEUE_LIMIT = 200;
  const TITLE_WAIT_MS = 1000;

  window.dataLayer = window.dataLayer || [];
  window.gtag = window.gtag || function gtag() { window.dataLayer.push(arguments); };

  let consent = 'pending';
  let loaded = false;
  const queue = [];

  function send(...command) {
    if (consent === 'granted') window.gtag(...command);
    else if (consent === 'pending' && queue.length < QUEUE_LIMIT) queue.push(command);
  }

  function loadAnalytics() {
    if (loaded) return;
    loaded = true;
    window.gtag('js', new Date());
    window.gtag('config', MEASUREMENT_ID, { transport_type: 'beacon', anonymize_ip: true });
    const script = document.createElement('script');
    script.async = true;
    script.src = `https://www.googletagmanager.com/gtag/js?id=${MEASUREMENT_ID}`;
    document.head.appendChild(script);
    for (const command of queue.splice(0)) window.gtag(...command);
  }

  function signalsNoTracking(config) {
    const gpc = navigator.globalPrivacyControl === true && config.initialCategories?.respect_gpc !== false;
    const dnt = (navigator.doNotTrack === '1' || window.doNotTrack === '1') && config.initialCategories?.respect_dnt !== false && !config.ignoreDoNotTrack;
    return gpc || dnt;
  }

  function choose(preferences) {
    const config = window.DG_BANNER_API?.config();
    const onLoad = preferences.action === 'page_load';
    const { isCustomised, cookieOptions } = preferences.consentPreferences;
    if (onLoad && config && !config.testMode && !isCustomised && signalsNoTracking(config)) return;
    const decided = !onLoad || isCustomised || config?.showBanner === false;
    const enabled = cookieOptions.some(option => option.gtm_key === PERFORMANCE_CATEGORY && option.isEnabled);
    const next = enabled ? 'granted' : decided ? 'denied' : 'pending';
    if (consent === 'granted' && next === 'denied') {
      window.location.reload();
      return;
    }
    consent = next;
    if (consent === 'granted') loadAnalytics();
    if (consent === 'denied') queue.length = 0;
  }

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
      if (consent === 'granted') window.gtag('event', 'page_view', { page_location: pageLocation, page_title: document.title });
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

  window.dgEvent = window.dgEvent || [];
  window.dgEvent.push({ event: 'block_reload', block: true });
  window.dgEvent.push({ event: 'initial_preference_callback', params: choose });
  window.dgEvent.push({ event: 'preference_callback', params: choose });
  const containerId = location.hostname === PRODUCTION_HOST ? PRODUCTION_CONTAINER_ID : STAGING_CONTAINER_ID;
  const loader = document.createElement('script');
  loader.async = true;
  loader.src = `https://api.consentjs.datagrail.io/${DATAGRAIL_CUSTOMER_ID}/${containerId}/consent-loader.js`;
  document.head.prepend(loader);

  const linkText = control => control.getAttribute('aria-label') ?? control.innerText.trim().split('\n')[0];
  const homeSection = control =>
    control.closest('[data-home-section]')?.dataset.homeSection ?? control.closest('header, main, footer')?.localName ?? 'sidebar';

  document.addEventListener('click', event => {
    const control = event.target instanceof Element ? event.target.closest('a[href], button') : null;
    if (!control) return;
    if (control.dataset.testid === 'privacy-choices' && window.DG_BANNER_API) {
      event.preventDefault();
      window.DG_BANNER_API.showConsentBanner();
      return;
    }
    const vote = /^helpful-(yes|no)/.exec(control.dataset.testid ?? '')?.[1];
    if (vote) {
      send('event', vote === 'yes' ? 'page_vote_up' : 'page_vote_down', {
        event_category: 'Page vote',
        value: location.pathname,
        non_interaction: true,
        anonymize_ip: true,
      });
      return;
    }
    if (location.pathname !== '/') return;
    const params = { section: homeSection(control), link_text: linkText(control) };
    send('event', 'home_click', control instanceof HTMLAnchorElement ? { ...params, link_url: control.href } : params);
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
      send('event', 'home_section_view', { section });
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
