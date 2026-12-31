// Bundles the web code of a module with Bun. The first argument names a JSON file with the job. It
// writes the graph in the form of esbuild's metafile. A job with `each` minifies those scripts, each
// on its own.
import { existsSync, mkdirSync, readFileSync, realpathSync, symlinkSync, writeFileSync } from "node:fs";
import { isBuiltin } from "node:module";
import { dirname, extname, join, relative, resolve } from "node:path";

const { each, app, entry, source, alias, external, out, graph, names, wasm, splitting, minify, define } =
  JSON.parse(readFileSync(process.argv[2], "utf8"));

// Stands before the name of a module of Node in a call that Bun must not answer.
const MISSING = "exact:missing/";
const HINT = "The module is built into Node and is not in a browser.";

// A place counts columns from zero, as esbuild's does.
const fail = (refused, logs) => {
  const errors = logs.filter(log => log.level === "error").map(({ message, position: at }) => {
    const place = at ? `\n\n    ${named(at.file)}:${at.line}:${at.column - 1}:\n      ${at.lineText}` : "";
    const name = message.split(`"${MISSING}`)[1]?.split('"')[0];
    return name ? `Could not resolve "${name}"${place}\n\n${HINT}` : message + place;
  });
  console.error([...new Set([...refused, ...errors])].join("\n\n").replaceAll(MISSING, ""));
  process.exit(1);
};
const slashes = path => path.replaceAll("\\", "/");
const named = path => slashes(relative(process.cwd(), path));

const common = { outdir: out, target: "browser", format: "esm", env: "disable", define, throw: false };
if (each) {
  // `bun build --no-bundle` takes `typeof require` for "function", which no browser has.
  const outside = {
    name: "outside",
    setup: build => build.onResolve({ filter: /.*/ }, ({ path, kind }) =>
      kind.startsWith("entry-point") ? undefined : { path, external: true }),
  };
  const built = await Bun.build({
    ...common, entrypoints: each, naming: "[name].mjs", minify: true, plugins: [outside],
  });
  if (!built.success) fail([], built.logs);
  process.exit();
}

// Bun names files in comments and in its graph from here. It started elsewhere, because it reads the
// `bunfig.toml` and `.env` of the directory where it starts.
const links = process.cwd();
process.chdir(app);

const DISABLED = "disabled";
const ITSELF = "itself";
// What esbuild reads without a setting, and WebAssembly. Bun would copy any other file.
const KINDS = new Set(["", ".js", ".mjs", ".cjs", ".jsx", ".ts", ".mts", ".cts", ".tsx", ".json", ".txt", ".css", ".wasm"]);
const ENDS = ["", ".js", ".json", ".mjs", ".cjs", ".ts", ".tsx", ".jsx", "/index.js", "/index.ts"];

// The nearest package.json above a file with an object in its `browser` field, and its directory.
const packages = new Map();
const packageOf = dir => {
  if (!packages.has(dir)) {
    const file = join(dir, "package.json");
    const up = dirname(dir);
    let found = up === dir ? {} : null;
    if (existsSync(file)) {
      try {
        const { browser, main = "index.js" } = JSON.parse(readFileSync(file, "utf8"));
        if (browser && typeof browser === "object") found = { dir, browser, main: join(main) };
      } catch {
        // Bun reports it if it needs the file.
      }
    }
    packages.set(dir, found ?? packageOf(up));
  }
  return packages.get(dir);
};

// What the `browser` field of the importing package says about `path`. A package goes also by the
// name of a file beside the importing one, as in Browserify.
const browserEntry = (path, from) => {
  const { dir, browser, main } = packageOf(from);
  if (!browser) return;
  let keys = [...ENDS.map(end => path + end), `./${slashes(relative(dir, join(from, path)))}`];
  if (path.startsWith(".")) {
    const file = slashes(relative(dir, resolve(from, path)) || main);
    keys = ENDS.flatMap(end => [`./${file}${end}`, file + end]);
  }
  const key = keys.find(key => Object.hasOwn(browser, key));
  return browser[key];
};

// The file of an installed package with the name of a module of Node, which Bun's resolver answers
// with its own copy. Under the name of a link, Bun finds the package and applies its `exports`. Bun
// reads a directory only once, so each link has its own.
let linked = 0;
const installed = async ({ path, from, kind }) => {
  const [, name, rest] = /^((?:@[^/]+\/)?[^/]+)(.*)$/.exec(path);
  for (let dir = from; ; dir = dirname(dir)) {
    const folder = join(dir, "node_modules", name);
    if (existsSync(folder)) {
      const home = join(links, `link-${linked++}`);
      mkdirSync(join(home, "node_modules"), { recursive: true });
      symlinkSync(folder, join(home, "node_modules", "linked"), "junction");
      const main = join(home, "find.js");
      const wanted = JSON.stringify(`linked${rest}`);
      let found;
      const find = build => build.onLoad({ filter: /.*/ }, ({ path }) => {
        if (path === main) return;
        found = path;
        return { contents: "", loader: "js" };
      });
      await Bun.build({
        entrypoints: [main],
        files: { [main]: kind === "require-call" ? `require(${wanted});` : `import ${wanted};` },
        target: "browser",
        throw: false,
        plugins: [{ name: "find", setup: find }],
      });
      if (found) return found;
    }
    if (dirname(dir) === dir) return null;
  }
};

const loaderOf = file => extname(file).slice(1).replace(/^[cm]/, "") || "js";
const scan = file => new Bun.Transpiler({ loader: loaderOf(file) }).scan(readFileSync(file, "utf8"));

const isCommon = file => {
  try {
    const { exports, imports } = scan(file);
    return !exports.length && !imports.some(({ kind }) => kind === "import-statement");
  } catch {
    return false; // Bun reports the place.
  }
};

const resolved = (path, from) => {
  try {
    return Bun.resolveSync(path, from);
  } catch {
    return null;
  }
};

// Whether a file asks for itself, also by the name of its package or as `./file.js` in TypeScript.
const itself = (path, from, importer) => {
  const file = resolved(path, from);
  return existsSync(file ?? "") && realpathSync(file) === realpathSync(importer);
};

const refused = [];
// The files that answer the names of modules of Node, or null. A build only asks, because another
// build within a resolver never ends, and the next build uses the answers.
const answers = new Map();
const answer = ask => {
  const key = JSON.stringify(ask);
  if (!answers.has(key)) answers.set(key, undefined);
  return answers.get(key);
};
// The modules of Node that a file asks for and nothing answers. A library can ask within `try`, and
// only Bun knows that. It accepts there a name that it cannot resolve, so the next build changes the names.
const missing = new Map();
const withoutNode = (text, names) => {
  for (const name of names) {
    const call = new RegExp(`(\\b(?:require|import)\\s*\\((?:\\s|/\\*[^]*?\\*/)*)(["'\`])${name}\\2`, "g");
    text = text.replace(call, `$1$2${MISSING}${name}$2`);
  }
  return text;
};
// Bun calls a function that it never writes for a file that imports itself lazily. Such an import
// stays outside until the file has an output. A file in `alone` has none, because no other file
// imports it lazily, so a module that exports the same names gives it one.
const OWN = "exact:own/";
const own = new Set();
const alone = new Set();
// Bun turns a CommonJS file that only sets properties of `exports` into an ES module. A lazy import
// then takes `exports.default` for its default export, where Node and esbuild take all of `exports`.
const wrapped = new Set();
const resolver = {
  name: "exact",
  setup(build) {
    build.onResolve({ filter: /^(?![A-Za-z]:|\/)/ }, ({ path, importer, resolveDir, kind }) => {
      if (Object.hasOwn(alias, path)) return { path: alias[path] };
      if (external.includes(path)) return { path, external: true };
      const from = resolveDir ?? dirname(importer);
      if (kind === "dynamic-import" && itself(path, from, importer)) {
        const file = named(importer);
        if (alone.has(file)) return { path: file, namespace: ITSELF };
        own.add(file);
        return { path: OWN + file, external: true };
      }
      const value = browserEntry(path, from);
      // Bun gives a file with `false` no default export.
      if (value === false) return { path, namespace: DISABLED };
      if (!isBuiltin(path)) return;
      // Bun prefers its own copy of such a module to a package with the name and to a `browser` entry.
      const ask = value ? { path: value, from: packageOf(from).dir, kind } : { path, from, kind };
      const file = value?.startsWith(".") ? resolved(value, ask.from)
        : ask.path.startsWith("node:") ? null : answer(ask);
      if (file) return { path: file };
      if (file === null) missing.set(importer, (missing.get(importer) ?? new Set()).add(path));
      refused.push(`Could not resolve "${path}"\n\n    ${named(importer)}\n\n${HINT}`);
      return { path, namespace: DISABLED };
    });
    build.onLoad({ filter: /.*/, namespace: DISABLED }, () => ({ contents: "module.exports = {};", loader: "js" }));
    build.onLoad({ filter: /.*/, namespace: ITSELF }, ({ path }) => {
      const file = JSON.stringify(resolve(path));
      if (isCommon(resolve(path))) return { contents: `module.exports = require(${file});`, loader: "js" };
      const main = scan(resolve(path)).exports.includes("default") ? `export { default } from ${file};` : "";
      return { contents: `export * from ${file};${main}`, loader: "js" };
    });
    build.onLoad({ filter: /\.[cm]?[jt]sx?$/, namespace: "file" }, ({ path }) => {
      const wrap = wrapped.has(named(path));
      if (!wrap && !missing.has(path)) return;
      const contents = withoutNode(readFileSync(path, "utf8"), missing.get(path) ?? []);
      // A file that reads `module` stays CommonJS, and `typeof` does no harm in an ES module.
      return { contents: contents + (wrap ? "\n;(() => typeof module)();" : ""), loader: loaderOf(path) };
    });
  },
};

const main = source ? join(process.cwd(), "<stdin>.mjs") : resolve(entry);
const build = () => Bun.build({
  ...common,
  entrypoints: [main],
  files: source ? { [main]: readFileSync(source, "utf8") } : {},
  jsx: { runtime: "classic" },
  loader: { ".wasm": "file" },
  naming: { entry: names, chunk: "chunk-[hash].mjs", asset: wasm },
  splitting,
  // The publisher renames the files, and the page loads each with its integrity.
  modulePreload: false,
  minify,
  plugins: [resolver],
  metafile: true,
});
// The output of each file that the page loads on its own.
const outputOf = ({ metafile }) => new Map(Object.entries(metafile?.outputs ?? {})
  .filter(([, { entryPoint }]) => entryPoint)
  .map(([path, { entryPoint }]) => [slashes(entryPoint), path]));
// Builds again while a build finds something that changes the next one.
const known = () => [alone, wrapped, answers, ...missing.values()]
  .reduce((sum, { size }) => sum + size, 0);
let built, lazy, before;
do {
  before = known();
  refused.length = 0;
  built = await build();
  lazy = outputOf(built);
  for (const file of own) if (!lazy.has(file)) alone.add(file);
  const lazily = Object.values(built.metafile?.inputs ?? {}).flatMap(({ imports }) => imports)
    .filter(({ kind }) => kind === "dynamic-import").map(({ entryPoint, path }) => slashes(entryPoint ?? path));
  for (const file of [...lazily, ...alone])
    if (/\.c?js$/.test(file) && existsSync(file) && isCommon(file)) wrapped.add(file);
  for (const [ask, file] of answers) if (file === undefined) answers.set(ask, await installed(JSON.parse(ask)));
} while (built.success && known() > before);
// Bun gives the style sheet of a script the script's name. An import `with { type: "text" }` makes none.
if (built.logs.some(({ message }) => message.startsWith("Multiple files share the same output path")))
  fail(["package styles and assets separately"], []);
const outputs = [];
const { metafile } = built;
if (built.success) {
  // An import can give the type of a file: `with { type: "text" }`. Bun does not copy such a file.
  const copied = new Set(built.outputs.filter(({ kind }) => kind === "asset").map(({ path }) => extname(path)));
  for (const path of Object.keys(metafile.inputs)) {
    const kind = extname(path);
    if (KINDS.has(kind) || path.startsWith(DISABLED + ":") || !copied.has(kind)) continue;
    refused.push(`No loader is configured for "${kind}" files: ${slashes(path)}`);
  }
  for (const { path } of built.outputs) {
    outputs.push(path);
    if (path.endsWith(".mjs")) {
      // The publisher gives a lazy import of a CommonJS module its names, which Bun does only for some.
      const text = readFileSync(path, "utf8");
      // A lazy import `with` a type loads a script that exports the value.
      const typed = /(import\("\.\/[^"]+"), \{ with: \{[^}]*\} \}\)/g;
      let plain = text.replaceAll(MISSING, "").replace(typed, "$1)")
        .replace(/(import\("\.\/[^"]+"\))\.then\(\(m\)=>\w*__toESM\w*\(m\.default(?:,1)?\)\)/g, "$1");
      for (const file of own)
        plain = plain.replaceAll(`import(${JSON.stringify(OWN + file)})`, `import(${JSON.stringify(lazy.get(file))})`);
      if (plain !== text) writeFileSync(path, plain);
    }
  }
}
if (refused.length || !built.success) fail(refused, built.logs);

const input = path => {
  if (path === "<stdin>.mjs") return "<stdin>";
  return path.startsWith(DISABLED + ":") ? `(${DISABLED})${path.slice(DISABLED.length)}` : slashes(path);
};
const inputs = Object.entries(metafile.inputs)
  .filter(([path]) => !path.startsWith(ITSELF + ":"))
  .map(([path, { imports }]) => [input(path), { imports: imports.map(({ path, kind }) => ({ path, kind })) }]);
const chunks = new Map(Object.entries(metafile.outputs).map(([path, output]) => [resolve(out, path), output]));
const files = outputs.map(path => {
  const { exports = [], entryPoint } = chunks.get(resolve(path)) ?? {};
  return [slashes(path), { exports, entryPoint: entryPoint && input(entryPoint) }];
});
writeFileSync(graph, JSON.stringify({ inputs: Object.fromEntries(inputs), outputs: Object.fromEntries(files) }));
