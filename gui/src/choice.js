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

// A <dialog> shown modal for as long as it is in the page ({@attach modal}): the keyboard stays
// in it, and Escape or a click beside it fires its `oncancel`. When it goes, the focus goes back
// where it was.

/** @param {HTMLDialogElement} d */
export function modal(d) {
  const back = /** @type {HTMLElement | null} */ (document.activeElement);
  d.showModal();
  // A click on the backdrop reaches the dialog itself, at a point outside its box.
  d.addEventListener("click", (e) => {
    const r = d.getBoundingClientRect();
    if (e.target === d && (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)) d.dispatchEvent(new Event("cancel"));
  });
  return () =>
    setTimeout(() => {
      const now = document.activeElement;
      if (now && now !== document.body) return;
      if (back?.isConnected) back.focus();
    }, 0);
}
