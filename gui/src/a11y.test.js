import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { ask, mount } from "./confirm.js";
import { tabKeys } from "./tabs.js";

const src = (/** @type {string} */ f) => readFileSync(new URL(f, import.meta.url), "utf8");
const pages = readdirSync(new URL(".", import.meta.url)).filter((f) => /\.(svelte|js)$/.test(f) && !f.endsWith(".test.js"));

test("no page uses the browser's own confirm(): it is outside the Theme and the UI check", () => {
  for (const f of pages) assert.ok(!/(^|[^.\w])confirm\(/m.test(src(f)), f);
});

test("every action that deletes for good asks first", () => {
  for (const [f, call] of [
    ["Peers.svelte", "api.peerUnpair("],
    ["StorePanel.svelte", "storePrune"],
    ["UrTables.svelte", "api.urTableDelete("],
    ["Sources.svelte", "sourceRemove"],
  ]) {
    const s = src(f);
    assert.ok(s.includes(call), `${f} calls ${call}`);
    assert.ok(/await ask\(/.test(s), `${f} asks before ${call}`);
  }
});

test("ask() says no until a dialog is mounted, then answers what the user chose", async () => {
  assert.equal(await ask("Delete?", "Delete"), false);
  /** @type {any[]} */
  const seen = [];
  const unmount = mount((text, yes) => (seen.push([text, yes]), Promise.resolve(true)));
  assert.equal(await ask("Delete?", "Delete"), true);
  assert.deepEqual(seen, [["Delete?", "Delete"]]);
  unmount();
  assert.equal(await ask("Delete?", "Delete"), false);
});

/** A tablist of three fake tabs. */
function tablist() {
  /** @type {string[]} */
  const log = [];
  const tabs = ["a", "b", "c"].map((id) => ({ id, focus: () => log.push(`focus ${id}`), click: () => log.push(`click ${id}`) }));
  return { log, tabs, list: { querySelectorAll: () => tabs } };
}
const key = (/** @type {any} */ t, /** @type {string} */ k) => {
  const e = { key: k, target: t.tabs[0], currentTarget: t.list, prevented: false, preventDefault() { this.prevented = true; } };
  tabKeys(/** @type {any} */ (e));
  return e.prevented;
};

test("arrow keys, Home and End move between tabs and show the one reached", () => {
  let t = tablist();
  assert.equal(key(t, "ArrowRight"), true);
  assert.deepEqual(t.log, ["focus b", "click b"]);
  t = tablist();
  key(t, "ArrowLeft");
  assert.deepEqual(t.log, ["focus c", "click c"], "Left from the first wraps to the last");
  t = tablist();
  key(t, "End");
  assert.deepEqual(t.log, ["focus c", "click c"]);
  t = tablist();
  assert.equal(key(t, "Enter"), false);
  assert.deepEqual(t.log, [], "other keys are left alone");
});

test("every tablist has its keys, its panel and one tab in the Tab order", () => {
  for (const f of pages.filter((f) => f.endsWith(".svelte") && src(f).includes('role="tablist"'))) {
    const s = src(f);
    assert.ok(/role="tablist"[^>]*onkeydown=\{tabKeys\}/.test(s), `${f}: arrow keys`);
    assert.ok(/role="tabpanel"/.test(s), `${f}: a tabpanel`);
    assert.ok(/aria-controls=/.test(s), `${f}: aria-controls`);
    assert.ok(/role="tab"[^>]*tabindex=/.test(s), `${f}: roving tabindex`);
  }
});

/** A fake page: a choice with two buttons, a Resign… button and the board's tab stop. */
function page() {
  /** @type {string[]} */
  const log = [];
  const el = (/** @type {string} */ name) => ({ isConnected: true, focus() { log.push(name); doc.activeElement = this; } });
  const body = {};
  const doc = { body, activeElement: /** @type {any} */ (body), querySelector: () => board };
  const first = el("first"), back = el("back"), board = el("board");
  const node = { querySelector: () => first };
  return { log, doc, body, first, back, node };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

test("a choice takes the focus when it appears, and gives it back when it goes (#542)", async () => {
  const { choice } = await import("./choice.js");
  const p = page();
  globalThis.document = /** @type {any} */ (p.doc);
  try {
    const a = choice(/** @type {any} */ (p.node), () => /** @type {any} */ (p.back));
    assert.equal(p.doc.activeElement, p.first, "the choice's first button has the focus");
    p.doc.activeElement = p.body; // the button pressed went with the choice
    a.destroy();
    await settle();
    assert.equal(p.doc.activeElement, p.back, "back on the button that opened it");

    const q = page();
    globalThis.document = /** @type {any} */ (q.doc);
    q.back.isConnected = false; // the Game ended: Resign… is gone
    const b = choice(/** @type {any} */ (q.node), () => /** @type {any} */ (q.back));
    q.doc.activeElement = q.body;
    b.destroy();
    await settle();
    assert.deepEqual(q.log, ["first", "board"], "otherwise on the board");

    const r = page();
    globalThis.document = /** @type {any} */ (r.doc);
    choice(/** @type {any} */ (r.node)).destroy();
    r.doc.activeElement = /** @type {any} */ ({}); // the user clicked elsewhere first
    await settle();
    assert.deepEqual(r.log, ["first"], "a focus the user moved stays where it is");
  } finally {
    // @ts-ignore
    delete globalThis.document;
  }
});

test("the resign and move choices on both Play pages are named groups that take the focus (#542)", () => {
  for (const f of ["Play.svelte", "PlayOnline.svelte"]) {
    const s = src(f);
    for (const key of ["resign_ask", "choose"]) {
      const re = new RegExp(`<div[^\\n]*role="group"[^\\n]*aria-labelledby="([^"]+)"[^\\n]*use:choice[^\\n]*\\n\\s*<p id="\\1">\\{t\\("play\\.${key}"\\)`);
      assert.ok(re.test(s), `${f}: play.${key}`);
    }
  }
});

test("a modal dialog keeps the focus while it is open, and gives it back when it goes", async () => {
  const { modal } = await import("./choice.js");
  /** @type {string[]} */
  const log = [];
  const body = {};
  /** @type {any} */
  const doc = { body, activeElement: null };
  const opener = { isConnected: true, focus() { log.push("opener"); doc.activeElement = this; } };
  doc.activeElement = opener;
  globalThis.document = doc;
  try {
    /** @type {any} */
    let onclick = null;
    const box = { left: 100, right: 300, top: 100, bottom: 200 };
    const d = {
      showModal: () => log.push("modal"),
      addEventListener: (/** @type {string} */ _, /** @type {any} */ f) => (onclick = f),
      getBoundingClientRect: () => box,
      dispatchEvent: (/** @type {Event} */ e) => log.push(e.type),
    };
    const gone = modal(/** @type {any} */ (d));
    assert.deepEqual(log, ["modal"]);
    onclick({ target: d, clientX: 150, clientY: 150 }); // on the dialog's own padding
    onclick({ target: {}, clientX: 50, clientY: 50 }); // on something in it
    assert.deepEqual(log, ["modal"], "a click in the dialog closes nothing");
    onclick({ target: d, clientX: 50, clientY: 150 });
    assert.deepEqual(log, ["modal", "cancel"], "a click beside it cancels");
    log.length = 1;
    doc.activeElement = body; // the dialog went with the focus in it
    gone();
    await settle();
    assert.deepEqual(log, ["modal", "opener"], "back on the button that opened it");

    log.length = 0;
    doc.activeElement = opener;
    const again = modal(/** @type {any} */ (d));
    doc.activeElement = {}; // the user clicked elsewhere first
    again();
    await settle();
    assert.deepEqual(log, ["modal"], "a focus the user moved stays where it is");
  } finally {
    // @ts-ignore
    delete globalThis.document;
  }
});

test("a button that shows only a symbol has a name a screen reader can say", () => {
  let seen = 0;
  for (const f of pages.filter((f) => f.endsWith(".svelte"))) {
    for (const line of src(f).split("\n")) {
      if (!/<button[^\n]*>\s*[↺×✕▶◀]\s*<\/button>/.test(line)) continue;
      seen++;
      assert.ok(/aria-label=/.test(line), `${f}: ${line.trim()}`);
    }
  }
  assert.ok(seen >= 8, `the check found the symbol buttons (${seen})`);
});

test("a modal is a <dialog> shown modal, not a div that leaves the keyboard on the page behind", () => {
  for (const f of pages.filter((f) => f.endsWith(".svelte"))) {
    assert.ok(!/aria-modal="true"/.test(src(f)), `${f}: a div with aria-modal`);
  }
  assert.equal(src("Engines.svelte").match(/<dialog[^>]*\{@attach modal\}/g)?.length, 2, "Engines.svelte: both dialogs");
  assert.match(src("Wizard.svelte"), /<dialog[^>]*\{@attach modal\}/, "Wizard.svelte: the install wizard and tour cards");
});
