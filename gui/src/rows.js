// Where a long list's rows go. A browser lays out no element taller than about 33.5 million px,
// so a list of millions of rows is given at most MAX_HEIGHT and its scroll position is stretched
// over all of its rows; the rows in sight are still one row's height apart.

export const MAX_HEIGHT = 1 << 24;

/** The list of `total` rows of `row` px in a view `view` px high: its height, the first row in
 * sight at scroll position `top`, and where row `i` goes when the list is scrolled to `top`. */
export function rowsView(/** @type {number} */ total, /** @type {number} */ row, /** @type {number} */ view) {
  const full = total * row;
  const height = Math.min(full, MAX_HEIGHT);
  const scale = full > height && height > view ? (full - view) / (height - view) : 1;
  return {
    height,
    at: (/** @type {number} */ top) => Math.floor((top * scale) / row),
    place: (/** @type {number} */ i, /** @type {number} */ top) => top + i * row - top * scale,
  };
}
