const valid = /^[A-Za-z0-9_-][A-Za-z0-9._:-]{0,190}$/;

export function implementation({config}, host = globalThis) {
  const session = new Map();
  const scope = () => {
    if (!config.appId) throw Error("Set app.id in app.json to persist keys");
    return "exact:kv:" + encodeURIComponent(config.appId) + ":";
  };
  function check(key) {
    if (!valid.test(key)) throw Error("Invalid storage key");
  }
  return {
    async getItem({key, persistent}) {
      check(key);
      return persistent ? host.localStorage.getItem(scope() + key) : session.get(key) ?? null;
    },
    async setItem({key, value, persistent}) {
      check(key);
      if (persistent) host.localStorage.setItem(scope() + key, value);
      else session.set(key, value);
      return true;
    },
    async removeItem({key, persistent}) {
      check(key);
      if (!persistent) return session.delete(key);
      const store = host.localStorage, full = scope() + key;
      if (store.getItem(full) === null) return false;
      store.removeItem(full);
      return true;
    },
    async listKeys({prefix, persistent}) {
      if (!persistent) return [...session.keys()].filter(k => k.startsWith(prefix)).sort();
      const store = host.localStorage, start = scope(), keys = [];
      for (let i = 0; i < store.length; i++) {
        const name = store.key(i);
        if (!name?.startsWith(start + prefix)) continue;
        const key = name.slice(start.length);
        if (valid.test(key)) keys.push(key);
      }
      return keys.sort();
    },
    destroy() { session.clear(); },
  };
}
