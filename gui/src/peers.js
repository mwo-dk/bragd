// Settings → Peers: how often the page asks the Helper for its view again.

/** Milliseconds between views: often while a code shows, less while Peers share, else never (0). */
export const pollEvery = (/** @type {any} */ v) => (v?.code ? 2000 : v?.on && v?.peers?.length ? 5000 : 0);
