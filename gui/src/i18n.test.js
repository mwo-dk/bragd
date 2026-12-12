import { test } from "node:test";
import assert from "node:assert/strict";

// The module keeps its state in a Svelte rune; outside Svelte a plain value does.
globalThis.$state = (/** @type {any} */ v) => v;
const { today } = await import("./i18n.svelte.js");

test("today is the local date, not the UTC one", () => {
  const tz = process.env.TZ;
  try {
    process.env.TZ = "Pacific/Auckland";
    assert.equal(today(new Date("2026-12-11T12:30:00Z")), "2026-12-12", "just after midnight in Auckland");
    process.env.TZ = "America/Los_Angeles";
    assert.equal(today(new Date("2026-12-12T03:00:00Z")), "2026-12-11", "the evening before in Los Angeles");
  } finally {
    if (tz === undefined) delete process.env.TZ;
    else process.env.TZ = tz;
  }
});
