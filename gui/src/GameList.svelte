<script>
  // A list of Games of any length: only the rows in sight (and a few around them) are asked of
  // Rust, as the list scrolls. A header click sorts by that column, when the list can sort. With
  // `onplayer`, a player's name is a button of its own.
  import { untrack } from "svelte";
  import { t, num } from "./i18n.svelte.js";
  import { rowsView } from "./rows.js";

  /** @type {{ fetch: (from: number, count: number) => Promise<{total: number, rows: any[], sides?: string[], ecoHead?: string}>, version: any, sort?: string, desc?: boolean, onsort?: (col: string) => void, onopen: (row: any) => void, onplayer?: (name: string) => void, selected?: number | null }} */
  let { fetch, version, sort = "", desc = false, onsort, onopen, onplayer, selected = null } = $props();

  const ROW = 28;
  const COLS = ["number", "white", "white_elo", "black", "black_elo", "result", "date", "event", "eco", "moves"];
  let total = $state(0);
  /** The two Sides' names, as Rust gives them with the rows. */
  let sides = $state(["", ""]);
  /** The `eco` column's heading where it holds something else (a match length, a Variant). */
  let ecoHead = $state("");
  const head = (/** @type {string} */ c) => (c === "white" && sides[0]) || (c === "black" && sides[1]) || (c === "eco" && ecoHead) || t(`db.col.${c}`);
  /** @type {any[]} */
  let rows = $state([]);
  let first = $state(0);
  let top = $state(0);
  let height = $state(400);
  let error = $state("");
  const fit = $derived(rowsView(total, ROW, height));

  async function load(/** @type {number} */ from) {
    const count = Math.ceil(height / ROW) + 20;
    try {
      const r = await fetch(from, count);
      total = r.total;
      sides = r.sides ?? sides;
      ecoHead = r.ecoHead ?? "";
      rows = r.rows;
      first = from;
      error = "";
    } catch (e) {
      error = String(/** @type {any} */ (e)?.reason ?? e);
    }
  }

  // Again when what is listed changes; scrolling loads through `scrolled`, not here.
  $effect(() => {
    version;
    untrack(() => load(Math.max(0, fit.at(top) - 10)));
  });

  function scrolled(/** @type {Event} */ e) {
    top = /** @type {HTMLElement} */ (e.currentTarget).scrollTop;
    const at = fit.at(top);
    if (at < first + 5 || at + Math.ceil(height / ROW) > first + rows.length - 5) load(Math.max(0, at - 10));
  }

  function key(/** @type {KeyboardEvent} */ e, /** @type {any} */ r) {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onopen(r);
    }
  }
</script>

<div class="list" role="table" aria-rowcount={total}>
  <div class="row head" role="row">
    {#each COLS as c}
      <span class="c {c}" role="columnheader" aria-sort={sort === c ? (desc ? "descending" : "ascending") : "none"}>
        {#if onsort}
          <button onclick={() => onsort(c)}>{head(c)}{sort === c ? (desc ? " ▾" : " ▴") : ""}</button>
        {:else}
          {head(c)}
        {/if}
      </span>
    {/each}
  </div>
  <div class="body" onscroll={scrolled} bind:clientHeight={height}>
    <div style="height: {fit.height}px; position: relative">
      {#each rows as r, i (r.id)}
        <div
          class="row"
          class:selected={selected === r.id}
          role="row"
          tabindex="0"
          style="top: {fit.place(first + i, top)}px"
          onclick={() => onopen(r)}
          onkeydown={(e) => key(e, r)}
        >
          {#each COLS as c}
            {#if onplayer && (c === "white" || c === "black") && r[c]}
              <span class="c {c}" role="cell"
                ><button class="name" title={t("player.open", { name: r[c] })} onclick={(e) => (e.stopPropagation(), onplayer(r[c]))} onkeydown={(e) => e.stopPropagation()}>{r[c]}</button
                ></span>
            {:else}
              <span class="c {c}" role="cell">{c === "number" ? num(r.n) : r[c === "white_elo" ? "whiteElo" : c === "black_elo" ? "blackElo" : c]}</span>
            {/if}
          {/each}
        </div>
      {/each}
    </div>
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .name {
    background: none;
    border: none;
    padding: 0;
    color: inherit;
    font: inherit;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-decoration: underline dotted;
    cursor: pointer;
  }
  .list {
    display: flex;
    flex-direction: column;
    min-height: 12rem;
    flex: 1;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    background: var(--raised);
    font-size: 0.9em;
  }
  .body {
    flex: 1;
    overflow-y: auto;
    min-height: 10rem;
    /* The page scrolls too: without a bound the list grows to every row's height, and every row is asked for. */
    max-height: 75vh;
  }
  .row {
    display: grid;
    grid-template-columns: 5.5rem 1fr 3.5rem 1fr 3.5rem 4.5rem 6rem 1fr 3rem 3.5rem;
    align-items: center;
    height: 28px;
    box-sizing: border-box;
    padding: 0 0.4rem;
    gap: 0.4rem;
    position: absolute;
    inset-inline: 0;
    cursor: pointer;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  }
  .row:hover,
  .row:focus-visible {
    background: color-mix(in srgb, var(--sel-bg) 35%, transparent);
  }
  .row.selected {
    background: var(--sel-bg);
    color: var(--sel-fg);
  }
  .row.head {
    position: static;
    font-weight: 600;
    cursor: default;
    background: var(--alt);
  }
  .head button {
    background: none;
    border: none;
    padding: 0;
    font-weight: 600;
    color: inherit;
  }
  .c {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .number,
  .white_elo,
  .black_elo,
  .moves {
    text-align: end;
    font-variant-numeric: tabular-nums;
  }
  .error {
    color: var(--red);
    margin: 0.3rem;
  }
  @media (max-width: 760px) {
    .row {
      grid-template-columns: 1fr 1fr 4rem;
    }
    .number,
    .white_elo,
    .black_elo,
    .date,
    .event,
    .eco,
    .moves {
      display: none;
    }
  }
</style>
