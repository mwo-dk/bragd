<script>
  // The sidebar, as bragd-core works it out from what is on: the Families as outer items when two
  // or more are on, one Family's items at the top when only it is, and always Clubs, Settings, Help
  // and What's new.
  import { t } from "./i18n.svelte.js";
  import HelperStatus from "./HelperStatus.svelte";

  /** @type {{ snap: any, page: any, collapsed: boolean, go: (page: any) => void, toggle: () => void, slices: Record<string, any[]> }} */
  let { snap, page, collapsed, go, toggle, slices } = $props();
  /** The Family folded open: one at a time, so Clubs, Settings and Help stay in view. @type {string | null} */
  let open = $state(null);

  const name = (/** @type {string} */ id) => snap.families.find((/** @type {any} */ f) => f.id === id)?.name ?? id;
  const families = $derived(
    snap.sidebar.kind === "families" ? snap.sidebar.families : snap.sidebar.kind === "one" ? [snap.sidebar.family] : [],
  );
  const isCurrent = (/** @type {string} */ family, /** @type {string} */ item) =>
    page.kind === "item" && page.family === family && (page.item === item || (item === "rules" && page.item === "learn"));
  $effect(() => {
    if (page.kind === "item") open = page.family;
  });
</script>

<nav class="sidebar" class:collapsed aria-label="Bragd">
  <div class="brand" role="img" aria-label="Bragd">
    <span class="runes">ᛒᚱᛅᚴᚦ</span>
    {#if !collapsed}<span class="word">Bragd</span>{/if}
  </div>
  {#if !collapsed}
    <div class="items">
      {#each families as f (f.id)}
        {#if snap.sidebar.kind === "families"}
          <button
            class="family"
            aria-expanded={open === f.id}
            onclick={() => (open = open === f.id ? null : f.id)}
          >
            {name(f.id)}
          </button>
        {/if}
        {#if snap.sidebar.kind === "one" || open === f.id}
          {#each f.items as item}
            <button
              class="item"
              class:nested={snap.sidebar.kind === "families"}
              class:current={isCurrent(f.id, item)}
              onclick={() => go({ kind: "item", family: f.id, item })}
            >
              {t(`sidebar.${item}`)}
            </button>
            {#if item === "databases"}
              {#each [...(slices[f.id] ?? []), ...(slices[""] ?? [])] as sl (sl.library + sl.name)}
                <button
                  class="item slice"
                  class:current={isCurrent(f.id, item) && page.slice?.name === sl.name && page.slice?.library === sl.library}
                  onclick={() => go({ kind: "item", family: f.id, item, slice: { library: sl.library, name: sl.name } })}
                >
                  {sl.name}
                </button>
              {/each}
            {/if}
          {/each}
        {/if}
      {/each}
    </div>
    <div class="always">
      <button class:current={page.kind === "clubs"} onclick={() => go({ kind: "clubs" })}>{t("sidebar.clubs")}</button>
      {#if snap.friends}<button data-walk="sidebar-friends" class:current={page.kind === "friends"} onclick={() => go({ kind: "friends" })}>{t("sidebar.friends")}</button>{/if}
      <button class:current={page.kind === "settings"} onclick={() => go({ kind: "settings" })}>{t("sidebar.settings")}</button>
      <button class:current={page.kind === "help"} onclick={() => go({ kind: "help" })}>{t("sidebar.help")} <kbd>F1</kbd></button>
      <button class:current={page.kind === "whats_new"} onclick={() => go({ kind: "whats_new" })}>{t("sidebar.whats_new")}</button>
    </div>
  {/if}
  <HelperStatus {collapsed} current={page.kind === "jobs"} open={() => go({ kind: "jobs" })} />
  <button class="fold" onclick={toggle} title={collapsed ? t("sidebar.expand") : t("sidebar.collapse")} aria-label={collapsed ? t("sidebar.expand") : t("sidebar.collapse")}>
    {collapsed ? "»" : "«"}
  </button>
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    width: 14rem;
    flex: 0 0 auto;
    background: var(--alt);
    border-inline-end: 1px solid var(--border);
    overflow: hidden auto;
  }
  .sidebar.collapsed {
    width: 3.2rem;
  }
  .brand {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 0.8rem 0.4rem 0.6rem;
    background: var(--brand);
    color: #d8b74a;
  }
  /* The rune wordmark, set in Noto Sans Runic as the brand art sets it (tools/brand/build-brand.py):
     tracking 0.12 em, strokes thickened by 0.02 em. optimizeSpeed: WebKitGTK shapes Runic with no
     direction, so every glyph gets no width (#2); without kerning and shaping it takes the font's
     own advances instead. */
  .runes {
    font-family: "Noto Sans Runic";
    text-rendering: optimizeSpeed;
    font-kerning: none;
    font-size: 2.15rem;
    line-height: 1.2;
    letter-spacing: 0.12em;
    margin-right: -0.12em;
    -webkit-text-stroke: 0.02em currentColor;
  }
  .collapsed .runes {
    font-size: 0.7rem;
  }
  .word {
    color: var(--brand-pale);
    font-size: 0.85rem;
    letter-spacing: 0.2em;
    text-transform: uppercase;
  }
  .items,
  .always {
    display: flex;
    flex-direction: column;
    padding: 0.4rem;
  }
  .items {
    flex: 1;
  }
  .always {
    border-top: 1px solid var(--border);
  }
  button {
    text-align: start;
    background: none;
    border: none;
    color: inherit;
    padding: 0.4rem 0.6rem;
    border-radius: var(--r-sm);
    cursor: pointer;
    font: inherit;
  }
  button:hover {
    background: color-mix(in srgb, var(--sel-bg) 35%, transparent);
  }
  button.current {
    background: var(--sel-bg);
    color: var(--sel-fg);
  }
  .family {
    font-weight: 600;
  }
  .nested {
    padding-inline-start: 1.5rem;
  }
  .slice {
    padding-inline-start: 2.6rem;
    font-size: 0.9em;
  }
  kbd {
    float: inline-end;
    font-size: 0.75em;
    color: var(--dim);
  }
  .fold {
    margin: 0.4rem;
    text-align: center;
  }
  @media (max-width: 760px) {
    .sidebar:not(.collapsed) {
      position: absolute;
      z-index: 10;
      inset-block: 0;
      inset-inline-start: 0;
      box-shadow: var(--shadow);
    }
  }
</style>
