// Play online's poll. Rust hands the page a `revision` that changes with everything but the running
// clocks; nothing here judges what changed.

/**
 * The view to show after a poll: the one already drawn, with only its clocks moved, while the
 * revision is the same, so the board is not drawn again; otherwise the new one.
 * @param {any} shown
 * @param {any} next
 */
export function fresh(shown, next) {
  if (!shown || !next || shown.revision !== next.revision) return next;
  if (shown.game && next.game) [shown.game.clocks, shown.clocks] = [next.game.clocks, next.clocks];
  return shown;
}
