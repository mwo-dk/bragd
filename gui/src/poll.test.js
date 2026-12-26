import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { poll } from "./poll.js";

// Lets the ask's promise and the poll's own steps after it run.
const settle = () => new Promise((r) => setImmediate(r));

test("a poll whose answer never comes asks once, however long it waits", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    let asked = 0;
    const stop = poll(() => (asked++, new Promise(() => {})), 2000, 0);
    for (let i = 0; i < 10; i++) {
      mock.timers.tick(2000);
      await settle();
    }
    assert.equal(asked, 1);
    stop();
  } finally {
    mock.timers.reset();
  }
});

test("each answer, or error, sets the next ask after the wait, until it is stopped", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    let asked = 0;
    const stop = poll(() => (++asked % 2 ? Promise.resolve() : Promise.reject(new Error("offline"))), 1000);
    mock.timers.tick(999);
    await settle();
    assert.equal(asked, 0, "the first ask waits too");
    for (let i = 0; i < 3; i++) {
      mock.timers.tick(1000);
      await settle();
    }
    assert.equal(asked, 3);
    stop();
    mock.timers.tick(5000);
    await settle();
    assert.equal(asked, 3, "nothing is asked once stopped");
  } finally {
    mock.timers.reset();
  }
});
