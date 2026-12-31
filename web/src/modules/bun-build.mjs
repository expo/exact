// Bundles the web code of a module with Bun. The first argument names a JSON file with the job. It
// writes the graph in the form of esbuild's metafile. A job with `each` minifies those scripts, each
// on its own.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { isBuiltin } from "node:module";
import { dirname, extname, join, relative, resolve } from "node:path";

const { each, app, entry, source, alias, external, out, graph, names, wasm, splitting, minify, define } =
  JSON.parse(readFileSync(process.argv[2], "utf8"));

// A place counts columns from zero, as esbuild's does.
const fail = (refused, logs) => {
  const errors = logs.filter(log => log.level === "error").map(({ message, position: at }) =>
    at ? `${message}\n\n    ${named(at.file)}:${at.line}:${at.column - 1}:\n      ${at.lineText}` : message);
  console.error([...new Set([...refused, ...errors])].join("\n\n"));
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

// What the `browser` field of the importing package says about `path`.
const browserEntry = (path, from) => {
  const { dir, browser, main } = packageOf(from);
  if (!browser) return;
  let keys = [path];
  if (path.startsWith(".")) {
    const file = slashes(relative(dir, resolve(from, path)) || main);
    keys = ENDS.flatMap(end => [`./${file}${end}`, file + end]);
  }
  const key = keys.find(key => Object.hasOwn(browser, key));
  return browser[key];
};

const installed = (name, from) => {
  for (let dir = from; ; dir = dirname(dir)) {
    if (existsSync(join(dir, "node_modules", name, "package.json"))) return true;
    if (dirname(dir) === dir) return false;
  }
};

const scan = file => {
  const loader = extname(file).slice(1).replace(/^[cm]/, "") || "js";
  return new Bun.Transpiler({ loader }).scan(readFileSync(file, "utf8"));
};

const isCommon = file => {
  try {
    const { exports, imports } = scan(file);
    return !exports.length && !imports.some(({ kind }) => kind === "import-statement");
  } catch {
    return false; // Bun reports the place.
  }
};

// Whether a file asks for itself, also by the name of its package.
const itself = (path, from, importer) => {
  if (path.startsWith(".")) return ENDS.some(end => resolve(from, path) + end === importer);
  try {
    return Bun.resolveSync(path, from) === importer;
  } catch {
    return false;
  }
};

const refused = [];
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
      if (typeof value === "string") return;
      // Bun prefers its own copy of such a module to a package with the name.
      if (!path.startsWith("node:") && installed(path, from)) return { path: Bun.resolveSync(path + "/", from) };
      refused.push(`Could not resolve "${path}"\n\n    ${named(importer)}\n\nThe module is built into Node and is not in a browser.`);
      return { path, namespace: DISABLED };
    });
    build.onLoad({ filter: /.*/, namespace: DISABLED }, () => ({ contents: "module.exports = {};", loader: "js" }));
    build.onLoad({ filter: /.*/, namespace: ITSELF }, ({ path }) => {
      const file = JSON.stringify(resolve(path));
      if (isCommon(resolve(path))) return { contents: `module.exports = require(${file});`, loader: "js" };
      const main = scan(resolve(path)).exports.includes("default") ? `export { default } from ${file};` : "";
      return { contents: `export * from ${file};${main}`, loader: "js" };
    });
    // A file that reads `module` stays CommonJS, and `typeof` does no harm in an ES module.
    build.onLoad({ filter: /\.c?js$/, namespace: "file" }, ({ path }) => {
      if (!wrapped.has(named(path))) return;
      return { contents: readFileSync(path, "utf8") + "\n;(() => typeof module)();", loader: "js" };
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
let built = await build();
// The output of each file that the page loads on its own.
const outputOf = () => new Map(Object.entries(built.metafile?.outputs ?? {})
  .filter(([, { entryPoint }]) => entryPoint)
  .map(([path, { entryPoint }]) => [slashes(entryPoint), path]));
let lazy = outputOf();
for (const file of own) if (!lazy.has(file)) alone.add(file);
const lazily = Object.values(built.metafile?.inputs ?? {}).flatMap(({ imports }) => imports)
  .filter(({ kind }) => kind === "dynamic-import").map(({ entryPoint, path }) => slashes(entryPoint ?? path));
for (const file of [...lazily, ...alone])
  if (/\.c?js$/.test(file) && existsSync(file) && isCommon(file)) wrapped.add(file);
if (built.success && (alone.size || wrapped.size)) {
  refused.length = 0;
  built = await build();
  lazy = outputOf();
}
// Bun gives the style sheet of a script the script's name. An import `with { type: "text" }` makes none.
if (built.logs.some(({ message }) => message.startsWith("Multiple files share the same output path")))
  fail(["package styles and assets separately"], []);
const outputs = [];
const { metafile } = built;
if (built.success) {
  for (const path of Object.keys(metafile.inputs)) {
    const kind = extname(path);
    if (KINDS.has(kind) || path.startsWith(DISABLED + ":")) continue;
    refused.push(`No loader is configured for "${kind}" files: ${slashes(path)}`);
  }
  for (const { path } of built.outputs) {
    outputs.push(path);
    if (path.endsWith(".mjs")) {
      // The publisher gives a lazy import of a CommonJS module its names, which Bun does only for some.
      const text = readFileSync(path, "utf8");
      let plain = text.replace(/(import\("\.\/[^"]+"\))\.then\(\(m\)=>\w*__toESM\w*\(m\.default(?:,1)?\)\)/g, "$1");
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
