import assert from "node:assert/strict";
import test from "node:test";
import {implementation} from "./index.mjs";

function session() {
  const values = new Map();
  const localStorage = {
    get length() { return values.size; },
    key: i => [...values.keys()][i],
    getItem: key => values.get(key) ?? null,
    setItem: (key, value) => values.set(key, value),
    removeItem: key => values.delete(key),
  };
  return appId => implementation({config: {appId}}, {localStorage});
}

test("only persistent keys cross sessions of the same app", async () => {
  const open = session();
  const first = open("example.a"), second = open("example.a"), other = open("example.b");
  const draft = {key: "note:1", persistent: false};
  const saved = {...draft, persistent: true};
  await first.setItem({...draft, value: "draft"});
  await first.setItem({...saved, value: ""});
  assert.equal(await first.getItem(draft), "draft");
  assert.equal(await second.getItem(draft), null);
  assert.equal(await second.getItem(saved), "");
  await first.setItem({...draft, value: "edited"});
  await first.setItem({...saved, value: "published"});
  assert.equal(await first.getItem(draft), "edited");
  assert.equal(await second.getItem(saved), "published");
  assert.equal(await other.getItem(saved), null);
  assert.deepEqual(await other.listKeys({prefix: "", persistent: true}), []);
  first.destroy();
  assert.equal(await first.getItem(draft), null);
  const next = open("example.a");
  assert.deepEqual(await next.listKeys({prefix: "note:", persistent: true}), ["note:1"]);
  assert.equal(await next.removeItem(saved), true);
  assert.equal(await next.removeItem(saved), false);
  assert.equal(await second.getItem(saved), null);
});

test("both stores enforce the same key limits and order", async () => {
  const provider = session()("example.a");
  for (const persistent of [true, false]) {
    for (const key of ["", ".hidden", ":bad", "a/b", "a\n", "a".repeat(192)]) {
      await assert.rejects(provider.setItem({key, persistent, value: "bad"}));
      await assert.rejects(provider.getItem({key, persistent}));
      await assert.rejects(provider.removeItem({key, persistent}));
    }
    const keys = ["aaG", "aaa", "a".repeat(191)];
    for (const key of keys) await provider.setItem({key, persistent, value: key});
    assert.deepEqual(await provider.listKeys({prefix: "aa", persistent}), keys);
  }
});
