import { test } from "node:test";
import assert from "node:assert/strict";
import { fresh } from "./online.js";

const view = (revision, clocks) => ({ revision, clocks: clocks.map((ms) => ({ left: String(ms), byoyomi: "" })), game: { state: { moves: [] }, clocks } });

test("a poll with the same revision keeps the board drawn and moves only the clocks", () => {
  const shown = view(7, [60000, 60000]);
  const state = shown.game.state;
  const kept = fresh(shown, view(7, [59700, 60000]));
  assert.equal(kept, shown);
  assert.equal(kept.game.state, state, "the board's State is the same object, so nothing is drawn again");
  assert.deepEqual(kept.game.clocks, [59700, 60000]);
  assert.deepEqual(kept.clocks.map((c) => c.left), ["59700", "60000"], "and the clocks as written out");
});

test("a new revision replaces the view", () => {
  const next = view(8, [59700, 60000]);
  assert.equal(fresh(view(7, [60000, 60000]), next), next);
  assert.equal(fresh(null, next), next, "the first poll");
});
