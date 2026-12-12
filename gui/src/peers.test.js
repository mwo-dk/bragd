import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { pollEvery } from "./peers.js";

test("the Peers page polls while a code shows or Peers share, and not otherwise", () => {
  assert.equal(pollEvery(null), 0);
  assert.equal(pollEvery({ on: false, peers: [{}], code: null }), 0);
  assert.equal(pollEvery({ on: true, peers: [], code: null }), 0);
  assert.equal(pollEvery({ on: true, peers: [{}], code: null }), 5000);
  assert.equal(pollEvery({ on: true, peers: [], code: ["123456", 100, 5] }), 2000);
});

// Issue 499: each poll makes a new view, so an effect reading it would tear its interval down
// and make it again every tick; and saving a setting already brings a fresh view.
test("the Peers page asks every Peer once when it opens, and its interval outlives a poll", () => {
  const s = readFileSync(new URL("Peers.svelte", import.meta.url), "utf8");
  assert.ok(!/void snap/.test(s), "a saved setting does not ask every Peer again");
  assert.match(s, /onMount\(\(\) => \{\s*api\.peersView\(true\)/);
  assert.match(s, /const every = \$derived\(pollEvery\(v\)\);/);
  const effect = s.slice(s.indexOf("$effect(() => {"), s.indexOf("});", s.indexOf("$effect(() => {")));
  assert.ok(!/\bv\b/.test(effect), "the interval's effect reads only `every`");
});
