// What the wizard, the tour cards and the notice area share: whether the wizard or
// cards are open, and the notices to show.
import * as api from "./api.js";
import { openPlace } from "./open.js";

export const guide = $state({
  wizard: false,
  /** The wizard opened by itself, on a first start: no choice of Families is made yet. */
  first: false,
  /** Tour cards still to show (bragd_core::tour::View). @type {any[]} */
  cards: [],
  /** @type {any[]} */
  notices: [],
  /** The Tip on screen (bragd_core::tips::Tip), or null. @type {any} */
  tip: null,
  /** The walkthrough under way (bragd_core::walk::View) and its step, from 0; notices wait. @type {{ w: any, at: number } | null} */
  walk: null,
  /** A Game is under way on screen: no Tip shows. */
  live: false,
});

/** The wizard, tour cards or a dialog is open over the page: they keep their own keys. */
export const overlaid = () => guide.wizard || guide.cards.length > 0 || !!document.querySelector("dialog[open]");

/**
 * An action of Play ran, by its key or from its button. Rust counts it and, once the button alone
 * ran it three times, hands back a hint naming the key; it shows where no notice waits.
 * @param {string} action "new", "undo", "flip", "throw" or "pass"
 * @param {boolean} byKey
 */
export function actionRan(action, byKey) {
  const free = !guide.notices.length && !guide.wizard && !guide.cards.length;
  api.actionRan(action, byKey, free).then(
    (/** @type {any} */ n) => n && !guide.notices.some((x) => x.id === n.id) && (guide.notices = [...guide.notices, n]),
    () => {},
  );
}

/**
 * Starts the walkthrough `w` (bragd_core::walk::View) where it was left, or over once it was
 * done, at its feature's place.
 * @param {any} w @param {any} snap @param {(page: any) => void} go
 */
export function startWalk(w, snap, go) {
  const at = w.reached < w.steps.length ? w.reached : 0;
  if (at === 0) api.walkReach(w.id, 0);
  guide.tip = null;
  guide.walk = { w, at };
  openPlace(snap, w.open, go);
}
