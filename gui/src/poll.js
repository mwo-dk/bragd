// Polling: the next ask is set only once the last one has an answer or an error, so a slow
// server never has a pile of asks from one page, and an older answer never lands after a newer.

/**
 * Calls `ask` `first` ms from now, then again `ms` after each of its answers settles, until the
 * function returned is called. `ms` may be a function, read after each answer. Each ask shows
 * its own errors; a rejection only sets the next ask.
 * @param {() => any} ask
 * @param {number | (() => number)} ms
 * @param {number} [first]
 * @returns {() => void} stops it
 */
export function poll(ask, ms, first = typeof ms === "function" ? ms() : ms) {
  let gone = false;
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let timer;
  const next = (/** @type {number} */ wait) => {
    if (!gone) timer = setTimeout(go, wait);
  };
  const go = () =>
    Promise.resolve()
      .then(ask)
      .catch(() => {})
      .finally(() => next(typeof ms === "function" ? ms() : ms));
  next(first);
  return () => ((gone = true), clearTimeout(timer));
}
