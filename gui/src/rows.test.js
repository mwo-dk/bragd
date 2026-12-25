import { test } from "node:test";
import assert from "node:assert/strict";
import { MAX_HEIGHT, rowsView } from "./rows.js";

const ROW = 28;

test("a short list scrolls one row per row's height", () => {
  const v = rowsView(1000, ROW, 600);
  assert.equal(v.height, 1000 * ROW);
  assert.equal(v.at(ROW * 500), 500);
  assert.equal(v.place(500, ROW * 500), 500 * ROW);
});

test("a list taller than a browser can lay out still reaches its last row", () => {
  // 13,479,096 Games, as LumbrasGigaBase OTB has: 377 million px at 28 px a row.
  const total = 13_479_096, view = 700;
  const v = rowsView(total, ROW, view);
  assert.ok(v.height <= MAX_HEIGHT && MAX_HEIGHT < 33_554_428, "under WebKit's and Chromium's limit");
  const end = v.height - view;
  const last = v.at(end);
  assert.equal(last + Math.floor(view / ROW), total, "the end shows the last rows");
  // The first row in sight sits at the top of the view, the next one a row below it.
  const top = end / 2, at = v.at(top);
  assert.ok(v.place(at, top) <= top && v.place(at, top) > top - ROW);
  assert.equal(v.place(at + 1, top) - v.place(at, top), ROW);
});
