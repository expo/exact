// The batches of files that each lazy import needs beyond those of the provider.
const files = /*files*/{};
const loads = {};
/*common{*/
// Each CommonJS file, and whether Node's rules give its importer the whole of `module.exports` as
// `default`. The bundler exports only `default` from such a file, but gives an import that it
// bundles in one file the other names too.
const common = /*interop*/{};
const named = (module, node) => {
  const names = module == null ? {} : Object.create(Object.getPrototypeOf(module));
  if (node || !module?.__esModule) Object.defineProperty(names, "default", {value: module, enumerable: true});
  if (module && typeof module === "object" || typeof module === "function") {
    for (const key of Object.getOwnPropertyNames(module)) {
      if (Object.hasOwnProperty.call(names, key)) continue;
      const {enumerable} = Object.getOwnPropertyDescriptor(module, key);
      Object.defineProperty(names, key, {get: () => module[key], enumerable});
    }
  }
  return names;
};
/*}else{*//*}common*/// Like the browser's own import, load a file once. A failed load is tried again at the next call.
export const __exactImport = name => loads[name] || (loads[name] =
  pinnedAll(files[name].map(batch => batch.map(([file, integrity]) => [new URL(file, import.meta.url).href, integrity])))
    /*common{*/.then(module => name in common ? named(module.default, common[name]) : module)
    /*}else{*//*}common*/.catch(error => { delete loads[name]; throw error; }));
