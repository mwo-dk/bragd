// A choice that appears in place of what was pressed (Resign…, two moves to one square): the
// focus goes to its first button, so the keyboard and a screen reader land in it. When it goes
// and took the focus with it, the focus goes back to `back()`, or else to the board.

/**
 * @param {HTMLElement} node
 * @param {() => HTMLElement | null | undefined} [back]
 */
export function choice(node, back) {
  node.querySelector("button")?.focus();
  return {
    destroy() {
      // After the page has redrawn, so a Resign… button shown again is there to take it.
      setTimeout(() => {
        const now = document.activeElement;
        if (now && now !== document.body) return;
        const to = back?.();
        (to?.isConnected ? to : /** @type {HTMLElement | null} */ (document.querySelector('.board [tabindex="0"]')))?.focus();
      }, 0);
    },
  };
}
