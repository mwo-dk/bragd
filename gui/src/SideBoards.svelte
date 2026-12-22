<script>
  // The Side boards window (`Bragd – Side boards`): the other boards of an online Tournament,
  // live, in a grid that fits whatever size the window is given, as one walks round the hall.
  // It shows the boards and clocks only: no spectators' Chat and no evaluation. Each board is
  // replayed in Rust from its moves.
  import { onDestroy } from "svelte";
  import * as api from "./api.js";
  import { setLanguage, t, num } from "./i18n.svelte.js";
  import Board from "./Board.svelte";
  import BackgammonBoard from "./BackgammonBoard.svelte";
  import Sprites from "./Sprites.svelte";

  /** @type {{ id: string }} */
  let { id } = $props();
  /** @type {any} */
  let tv = $state(null);
  let error = $state("");
  /** Each board's position, by its Game, and the moves it was replayed from. @type {Record<string, { moves: number, state: any }>} */
  let states = $state({});
  /** The boards left out, by number. @type {number[]} */
  let hidden = $state([]);

  api.snapshot().then((/** @type {any} */ s) => {
    setLanguage(s);
    const root = document.documentElement;
    root.dataset.look = s.appearance.look;
    root.toggleAttribute("data-dark", s.appearance.dark);
    root.style.colorScheme = s.appearance.dark ? "dark" : "light";
    for (const [name, value] of s.appearance.vars) root.style.setProperty(name, value);
  });

  async function refresh() {
    try {
      tv = await api.otView(id);
      error = "";
    } catch (e) {
      error = String(e);
      return;
    }
    const variant = tv.table.tournament.variant;
    for (const b of tv.boards) {
      if (states[b.game]?.moves === b.moves.length) continue;
      api.replay(variant, b.initial, b.moves).then(
        (st) => (states[b.game] = { moves: b.moves.length, state: st }),
        () => {},
      );
    }
  }
  refresh();
  const timer = setInterval(refresh, 2000);
  onDestroy(() => clearInterval(timer));

  const clock = (/** @type {any} */ c, /** @type {number} */ side) => {
    if (!c) return "";
    const s = Math.floor((c.left[side] ?? 0) / 1000);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  };
  const toggle = (/** @type {number} */ n) => (hidden = hidden.includes(n) ? hidden.filter((x) => x !== n) : [...hidden, n]);
</script>

<Sprites />
<main class="side">
  <header>
    <h1>{tv ? t("online_tournaments.side_boards.of", { name: tv.name }) : t("online_tournaments.side_boards")}</h1>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if tv}
      <fieldset>
        <legend>{t("online_tournaments.side_boards.choose")}</legend>
        {#each tv.boards as b (b.board)}
          <label><input type="checkbox" checked={!hidden.includes(b.board)} onchange={() => toggle(b.board)} /> {num(b.board + 1)}</label>
        {/each}
      </fieldset>
    {/if}
  </header>
  {#if tv && !tv.boards.length}<p class="dim">{t("online_tournaments.side_boards.none")}</p>{/if}
  <div class="grid">
    {#each tv?.boards.filter((/** @type {any} */ b) => !hidden.includes(b.board)) ?? [] as b (b.game)}
      <section class="card" aria-label={t("online_tournaments.board_n", { n: num(b.board + 1) })}>
        <p class="who"><span>{b.black}</span> <span class="clock">{clock(b.clock, 1 - b.whiteSeat)}</span></p>
        <div class="board">
          {#if states[b.game]?.state}
            {#if tv.family === "backgammon"}
              <BackgammonBoard state={states[b.game].state} />
            {:else}
              <Board state={states[b.game].state} family={tv.family} />
            {/if}
          {/if}
        </div>
        <p class="who"><span>{b.white}</span> <span class="clock">{clock(b.clock, b.whiteSeat)}</span></p>
        <p class="dim">{num(b.board + 1)} · {#if b.score && !b.result}{num(b.score[0])}–{num(b.score[1])} · {/if}{b.result || b.statusText}</p>
      </section>
    {/each}
  </div>
</main>

<style>
  .side {
    padding: 0.5rem;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: center;
  }
  h1 {
    font-size: 1rem;
    margin: 0;
  }
  fieldset {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    border: 1px solid var(--border);
    padding: 0.2rem 0.5rem;
  }
  legend {
    font-size: 0.85rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr));
    gap: 0.6rem;
    margin-top: 0.5rem;
  }
  .card {
    min-width: 0;
  }
  .board {
    aspect-ratio: 1;
  }
  .who {
    display: flex;
    justify-content: space-between;
    gap: 0.3rem;
    margin: 0.15rem 0;
    font-size: 0.85rem;
  }
  .clock {
    font-variant-numeric: tabular-nums;
  }
  .dim {
    color: var(--dim);
    font-size: 0.8rem;
    margin: 0.1rem 0;
  }
  .error {
    color: var(--red);
  }
</style>
