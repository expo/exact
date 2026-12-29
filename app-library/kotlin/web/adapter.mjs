// Thin browser-kind WebAssembly adapter for Kotlin/Wasm (LLP 1279 D2).
//
// Bridges Kotlin 2.5.0's Wasm-GC module, its compiler-generated `importObject`, and a fresh
// per-instance `WebAssembly.Memory` to `app-library/web/carrier.mjs`.

export const KOTLIN_WASM_OPTIONS = {
  builtins: ['js-string'],
  importedStringConstants: "'",
};

/**
 * Wraps a compiled Kotlin/Wasm `WebAssembly.Module` and its compiler-generated `importObject`
 * into a browser-kind library descriptor accepted by `app-library/web/carrier.mjs`.
 *
 * Each instantiation creates a fresh `WebAssembly.Memory` and binds `exact.wake` and `exact.read`
 * for that opening alone, so concurrent sessions share no state (P12) and a failed opening starts
 * cleanly on reopen.
 */
export function adaptKotlinWasm(wasmModule, importObject) {
  return {
    instantiate(exactImports) {
      const memory = new WebAssembly.Memory({ initial: 2 });
      const host = {
        wake: exactImports.exact.wake,
        read: exactImports.exact.read,
        grow(minBytes) {
          const need = minBytes >>> 0;
          const cur = memory.buffer.byteLength;
          if (need > cur) {
            const pages = Math.ceil((need - cur) / 65536);
            try {
              memory.grow(pages);
            } catch {
              return 0;
            }
          }
          return 1;
        },
      };
      const mergedImports = {
        ...importObject,
        intrinsics: {
          ...importObject.intrinsics,
          memory,
        },
        './exact-host.mjs': host,
      };
      const raw = new WebAssembly.Instance(wasmModule, mergedImports);
      return {
        exports: {
          ...raw.exports,
          memory,
        },
      };
    },
  };
}
