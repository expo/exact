export type NavPage = {
  route: string;
  path: string;
  source: string;
  description?: string;
  split?: boolean;
  sectionDescriptions?: Record<string, string>;
  hidden?: boolean;
  landing?: boolean;
};

export type NavTab = 'home' | 'learn' | 'reference';

export type NavSection = {
  title: string;
  tab: NavTab;
  card?: { title: string; description: string };
  pages: NavPage[];
};

export const sections: NavSection[] = [
  {
    title: 'Home',
    tab: 'home',
    pages: [
      {
        route: 'docs',
        path: '/docs',
        source: 'site/pages/home.md',
        landing: true,
        description: 'Build apps with Exact for the web, iOS and Android. Start with a working example, then add data, interactions and native features.',
      },
      {
        route: 'home',
        path: '/',
        source: 'site/pages/root.md',
        landing: true,
        description: 'Exact is an app framework from Expo for the web, iOS and Android.',
      },
    ],
  },
  {
    title: 'Get started',
    tab: 'home',
    pages: [
      {
        route: 'startHere',
        path: '/docs/start',
        source: 'site/pages/start.md',
        description: 'Install the exact command, create an app from Hello and run it on each platform your computer can build for.',
      },
      {
        route: 'startHereSite',
        path: '/docs/start-site',
        source: '@main/web/AUTHORING.md',
        description: 'Create pages, define routes and choose which parts of a website need JavaScript.',
      },
      {
        route: 'migration',
        path: '/docs/migrate',
        source: 'site/pages/migrate.md',
        description: 'Keep an existing app on Exact 2 while you try Exact 3 in a separate checkout.',
      },
    ],
  },
  {
    title: 'Learn',
    tab: 'learn',
    pages: [
      {
        route: 'contractForHumans',
        path: '/docs/learn/contract-for-humans',
        source: 'site/pages/contract.md',
        description: 'Connect a button to local state and test the counter in your browser.',
      },
      {
        route: 'webData',
        path: '/docs/learn/data',
        source: '@main/web/DATA.md',
        description: 'Connect a page to files, TypeScript, collections and network requests.',
      },
      {
        route: 'webInteractions',
        path: '/docs/learn/interactions',
        source: '@main/web/INTERACTIONS.md',
        description: 'Build interactive controls with events, state and browser navigation.',
      },
      {
        route: 'modules',
        path: '/docs/modules',
        source: '@main/modules/AUTHORING.md',
        description: 'Define an interface in Contract and implement it on each host.',
      },
      {
        route: 'game',
        path: '/docs/learn/games',
        source: '@main/game/GUIDE.md',
        description: 'Create a Rust game, simulate it one tick at a time and verify its behavior.',
      },
      {
        route: 'typescript',
        path: '/docs/learn/typescript',
        source: 'site/pages/typescript.md',
        description: 'Call a TypeScript function from a Contract resource and display the result on a web page.',
      },
    ],
  },
  {
    title: 'Platforms',
    tab: 'learn',
    pages: [
      {
        route: 'platforms',
        path: '/docs/platforms',
        source: 'site/pages/platforms/index.md',
        description: 'Compare the platforms Exact builds for, what each one needs and what waits until after the beta.',
      },
      {
        route: 'platformIos',
        path: '/docs/platforms/ios',
        source: 'site/pages/platforms/ios.md',
        description: 'Run an app in the iOS Simulator with live reload, and set its bundle identity and oldest iOS version.',
      },
      {
        route: 'platformAndroid',
        path: '/docs/platforms/android',
        source: 'site/pages/platforms/android.md',
        description: 'Build an Android APK, install it on an emulator or phone and see what Android shows today.',
      },
      {
        route: 'platformMacos',
        path: '/docs/platforms/macos',
        source: 'site/pages/platforms/macos.md',
        description: 'Run a native macOS app while you edit, then build it, sign it and notarize it for sharing.',
      },
      {
        route: 'platformLinux',
        path: '/docs/platforms/linux',
        source: 'site/pages/platforms/linux.md',
        description: 'Check an app against the Linux alpha, then run it in a GTK 4 window and package it for Debian.',
      },
      {
        route: 'platformWindows',
        path: '/docs/platforms/windows',
        source: 'site/pages/platforms/windows.md',
        description: 'Compile an app to a plan and open it in the Windows preview, a Win32 window drawn by the CPU painter.',
      },
      {
        route: 'platformTerminal',
        path: '/docs/platforms/terminal',
        source: 'site/pages/platforms/terminal.md',
        description: 'Write a view in character cells, run it in a terminal with live reload and build one executable.',
      },
    ],
  },
  {
    title: 'Examples',
    tab: 'learn',
    pages: [
      {
        route: 'notes',
        path: '/docs/examples/notes',
        source: '@main/apps/notes/README.md',
        description: 'Explore account-specific local storage and offline edits in the Notes app.',
      },
      {
        route: 'stocktake',
        path: '/docs/examples/stocktake',
        source: '@main/apps/stocktake/README.md',
        description: 'Run an inventory app that counts products using a camera or a product code.',
      },
    ],
  },
  {
    title: 'Delivery',
    tab: 'learn',
    pages: [
      {
        route: 'updates',
        path: '/docs/updates',
        source: '@main/toolchain/guides/app.md',
        description: 'Check an app, inspect a release plan and stage a signed mobile update.',
      },
      {
        route: 'store',
        path: '/docs/store',
        source: '@main/toolchain/guides/store.md',
        description: 'Prepare, sign and export iOS and Android packages for distribution.',
      },
    ],
  },
  {
    title: 'Reference',
    tab: 'reference',
    pages: [
      {
        route: 'commands',
        path: '/docs/reference/cli',
        source: '@main/cli/REFERENCE.md',
        description: 'Look up Exact commands, arguments, exit codes and JSON results.',
      },
      {
        route: 'diagnostics',
        path: '/docs/reference/diagnostics',
        source: '@main/diag/REFERENCE.md',
        description: 'Find an error by its diagnostic ID and compare failing and corrected examples.',
      },
      {
        route: 'elements',
        path: '/docs/reference/elements',
        source: '@main/web/ELEMENTS-AND-STYLES.md',
        description: 'Check the elements, attributes and styles the web compiler accepts.',
      },
      {
        route: 'webBuild',
        path: '/docs/reference/web',
        source: '@main/web/README.md',
        description: 'Inspect a static build, its output files and the checks the web compiler performs.',
      },
    ],
  },
  {
    title: 'Site',
    tab: 'home',
    pages: [
      {
        route: 'components',
        path: '/dev-components',
        source: 'site/fixtures/components.md',
        hidden: true,
        description: 'Every component the site renders, for its tests.',
      },
    ],
  },

  {
    title: 'For AI agents',
    tab: 'home',
    pages: [
      {
        route: 'agents',
        path: '/docs/agents',
        source: 'site/pages/agents.md',
        description: 'Give your coding agent the Exact guides, examples and command reference.',
      },
    ],
  },
];

export const searchSuggestions: { title: string; routes: string[] }[] = [
  { title: 'Get started', routes: ['startHere', 'startHereSite', 'migration'] },
  { title: 'Learn', routes: ['contractForHumans', 'platforms', 'webData', 'modules', 'game'] },
  { title: 'Reference', routes: ['commands', 'diagnostics', 'elements'] },
];

export const headTitles: Record<string, string> = {
  '/docs/reference/cli': 'Exact command reference',
};

export const tabs: { id: NavTab; title: string; icon: string }[] = [
  { id: 'home', title: 'Home', icon: 'symbol:icon.home' },
  { id: 'learn', title: 'Learn', icon: 'symbol:icon.book' },
  { id: 'reference', title: 'Reference', icon: 'symbol:icon.file' },
];

// Curated cards for the home page's Explore the docs grid (and its Markdown).
export const homeCards: { route: string; path: string; title: string; description: string; icon: string }[] = [
  {
    route: 'startHere',
    path: '/docs/start',
    title: 'Run your first app',
    description: 'Install the exact command, create an app from Hello and run it on each platform your computer can build for.',
    icon: 'symbol:icon.home',
  },
  {
    route: 'startHereSite',
    path: '/docs/start-site',
    title: 'Build a website',
    description: 'Create pages, define routes and choose which parts of a website need JavaScript.',
    icon: 'symbol:icon.globe',
  },
  {
    route: 'contractForHumans',
    path: '/docs/learn/contract-for-humans',
    title: 'Learn Contract',
    description: 'Connect a button to local state and test the counter in your browser.',
    icon: 'symbol:icon.book',
  },
  {
    route: 'game',
    path: '/docs/learn/games',
    title: 'Write a game',
    description: 'Create a Rust game, simulate it one tick at a time and verify its behavior.',
    icon: 'symbol:icon.layers',
  },
  {
    route: 'modules',
    path: '/docs/modules',
    title: 'Build a module',
    description: 'Define an interface in Contract and implement it on each host.',
    icon: 'symbol:icon.package',
  },
  {
    route: 'commands',
    path: '/docs/reference/cli',
    title: 'CLI reference',
    description: 'Look up Exact commands, arguments, exit codes and JSON results.',
    icon: 'symbol:icon.file',
  },
];

export const agentRows: { title: string; detail: string; anchor: string }[] = [
  { title: 'Start prompt', detail: 'The one file to read first', anchor: 'start-prompt' },
  { title: 'Markdown pages', detail: 'Add .md to any page URL', anchor: 'markdown-pages' },
  { title: 'llms.txt', detail: 'Every page in one index', anchor: 'llmstxt' },
  { title: 'sitemap.md', detail: 'Pages with type and prerequisites', anchor: 'sitemapmd' },
  { title: 'Terminal lookups', detail: 'Command help and diagnostics', anchor: 'terminal-lookups' },
  { title: 'Feedback', detail: 'Record an issue locally', anchor: 'feedback' },
];
