<script>
  // Learn the app: the walkthrough under way (bragd_core::walk). It rings the control its step
  // names (`data-walk="<anchor>"`) and says what to do there, from a panel at the window's edge
  // that moves away from the control rather than cover it. Nothing else is dimmed or blocked:
  // clicking the control itself does the step and moves on.
  import * as api from "./api.js";
  import { t } from "./i18n.svelte.js";
  import { guide } from "./guide.svelte.js";
  import { openPlace } from "./open.js";

  /** @type {{ snap: any, go: (page: any) => void }} */
  let { snap, go } = $props();

  const w = $derived(guide.walk?.w);
  const at = $derived(guide.walk?.at ?? 0);
  const step = $derived(w?.steps[at]);
  const last = $derived(!!w && at + 1 >= w.steps.length);
  /** The control is on screen. */
  let pointing = $state(false);
  /** The panel goes to the top while the control is in the bottom of the window. */
  let top = $state(false);
  /** @type {HTMLElement | undefined} */
  let panel = $state();
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  /** Step `at` is done: counted, then the next one, or the end. */
  function next() {
    if (!guide.walk) return;
    api.walkReach(w.id, at + 1);
    if (last) guide.walk = null;
    else guide.walk = { w, at: at + 1 };
  }
  const previous = () => guide.walk && at > 0 && (guide.walk = { w, at: at - 1 });
  const leave = () => (guide.walk = null);

  $effect(() => {
    if (!step) return;
    const anchor = step.anchor;
    /** @type {Element | null} */
    let ringed = null;
    const place = () => {
      const r = ringed?.getBoundingClientRect();
      top = !!r && !!panel && r.bottom > window.innerHeight - panel.offsetHeight - 24;
    };
    const find = () => {
      // The first one shown: a control may be in the page more than once (a narrow layout's copy).
      const el = [...document.querySelectorAll(`[data-walk="${anchor}"]`)].find((e) => e.getClientRects().length) ?? null;
      if (el !== ringed) {
        ringed?.removeAttribute("data-walk-on");
        el?.setAttribute("data-walk-on", "");
        el?.scrollIntoView({ block: "nearest", behavior: reduced ? "auto" : "smooth" });
        ringed = el;
      }
      pointing = !!el;
      place();
    };
    const watch = new MutationObserver(find);
    watch.observe(document.body, { subtree: true, childList: true });
    find();
    // Capture, so the control's own click runs first and the step moves on after it.
    const clicked = (/** @type {MouseEvent} */ e) => e.target instanceof Element && e.target.closest(`[data-walk="${anchor}"]`) && setTimeout(next);
    document.addEventListener("click", clicked, true);
    window.addEventListener("resize", place);
    document.addEventListener("scroll", place, true);
    return () => {
      watch.disconnect();
      document.removeEventListener("click", clicked, true);
      window.removeEventListener("resize", place);
      document.removeEventListener("scroll", place, true);
      ringed?.removeAttribute("data-walk-on");
    };
  });
</script>

{#if w && step}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <aside class="walk panel" class:top bind:this={panel} aria-labelledby="walk-title" onkeydown={(e) => e.key === "Escape" && (e.stopPropagation(), leave())}>
    <p class="count">{t("walk.title")} · {t("walk.step", { n: at + 1, of: w.steps.length })}</p>
    <h2 id="walk-title">{w.title}</h2>
    <p aria-live="polite">{step.text}</p>
    {#if !pointing}
      <p class="hint">{t("walk.not_here")} <button class="link" onclick={() => openPlace(snap, w.open, go)}>{t("walk.go_there")}</button></p>
    {/if}
    <div class="actions">
      <button onclick={previous} disabled={at === 0}>{t("walk.previous")}</button>
      <button class="primary" onclick={next}>{last ? t("walk.done") : t("walk.next")}</button>
      <button onclick={leave}>{t("walk.leave")}</button>
    </div>
  </aside>
{/if}

<style>
  .walk {
    position: fixed;
    z-index: 40;
    inset-inline-end: 1rem;
    bottom: 1rem;
    width: min(24rem, calc(100vw - 2rem));
    box-sizing: border-box;
    padding: 0.7rem 0.9rem;
    box-shadow: 0 0.4rem 1.2rem rgb(0 0 0 / 0.35);
  }
  .walk.top {
    bottom: auto;
    top: 1rem;
  }
  h2 {
    margin: 0 0 0.3rem;
    font-size: 1.05rem;
  }
  p {
    margin: 0 0 0.5rem;
  }
  .count,
  .hint {
    color: var(--dim);
    font-size: 0.9rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .link {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    text-decoration: underline;
  }
  :global([data-walk-on]) {
    outline: 3px solid var(--accent) !important;
    outline-offset: 3px;
  }
</style>
