<script>
  // Libraries: each with its Games, size, Duplicates and Near-duplicates; browse one, review
  // what was merged and what looks cut short (never merged on its own), "Dedupe now", its
  // Slices, a player's summary (from the search box or a name in a Games list), and the Source
  // priority that decides whose headers win.
  import * as k from "./knowledge.js";
  import { t, tn, num } from "./i18n.svelte.js";
  import GameList from "./GameList.svelte";
  import Replay from "./Replay.svelte";
  import JobLine from "./JobLine.svelte";
  import SliceEditor from "./SliceEditor.svelte";
  import Picker from "./Picker.svelte";
  import Player from "./Player.svelte";
  import { here, set } from "./nav.svelte.js";

  /** @type {{ family: string, engine: boolean, variants: any[], slice: any, position: any, onstep: (family: string, step: any) => void, onslices: () => void }} */
  let { family, engine, variants, slice = null, position, onstep, onslices } = $props();
  /** @type {any[]} */
  let libs = $state([]);
  // The Library open, its view, the Slice, player and Game in it are part of the place, so Back
  // returns to them; a Slice chosen in the sidebar opens its Library on it.
  const lib = $derived(libs.find((l) => l.path === (here.view.library ?? slice?.library)) ?? null);
  const view = $derived(here.view.library_view ?? (slice ? "slice" : "games"));
  const editing = $derived(lib?.slices.find((/** @type {any} */ s) => s.name === (here.view.slice_name ?? slice?.name)) ?? null);
  let player = $state("");
  /** The player whose summary shows. */
  const who = $derived(here.view.player ?? "");
  let find = $state("");
  let notFound = $state("");
  /** @type {[string, number][]} */
  let found = $state([]);
  /** @type {any} */
  let game = $state(null);
  /** @type {any} */
  let review = $state(null);
  /** @type {number | null} */
  let job = $state(null);
  /** The Export to Parquet job. @type {number | null} */
  let exporting = $state(null);
  /** The Source priority: the Sources shown, in order, and those that can be added. @type {{list: {id: string, name: string}[], choices: {id: string, name: string}[]}} */
  let priority = $state({ list: [], choices: [] });
  let newSource = $state("");
  let error = $state("");
  let message = $state("");
  /** @type {number | null} */
  let dragging = $state(null);

  async function load() {
    try {
      libs = await k.libraries(family);
      priority = await k.priorityGet(family);
    } catch (e) {
      error = k.why(e);
    }
  }
  $effect(() => {
    load();
  });

  // The Game the place names, read from the Library.
  $effect(() => {
    const id = here.view.game;
    if (id == null || !lib) game = null;
    else k.libraryGame(lib.path, id).then((g) => (game = g), (e) => (error = k.why(e)));
  });
  const openGame = (/** @type {number} */ id, more = {}) => set({ game: id, ...more });

  $effect(() => {
    if (lib && view === "review") k.libraryReview(lib.path, family).then((r) => (review = r), (e) => (error = k.why(e)));
  });

  const fetch = (/** @type {number} */ from, /** @type {number} */ count) => k.libraryRows(lib.path, { players: player.trim() ? [player] : [], family }, from, count);

  function showPlayer(/** @type {string} */ name) {
    found = [];
    set({ library: lib.path, library_view: "player", player: name, player_from: view === "player" ? here.view.player_from : view, game: null });
  }

  async function search(/** @type {SubmitEvent} */ e) {
    e.preventDefault();
    error = notFound = "";
    try {
      found = await k.libraryPlayers(lib.path, find);
      if (found.length === 1) showPlayer(found[0][0]);
      else if (!found.length) notFound = t("player.none_found", { text: find });
    } catch (e) {
      error = k.why(e);
    }
  }

  function choose(/** @type {any} */ l) {
    found = [];
    review = null;
    set({ library: l.path, library_view: "games", game: null, player: null, slice_name: null });
  }

  async function exportLib() {
    error = "";
    try {
      exporting = (await k.libraryExport(lib.path)) ?? exporting;
    } catch (e) {
      error = k.why(e);
    }
  }

  async function saveOrder(/** @type {string[]} */ list) {
    error = message = "";
    try {
      priority = await k.prioritySave(list, family);
      message = t("priority.saved");
    } catch (e) {
      error = k.why(e);
    }
  }

  function drop(/** @type {number} */ to) {
    if (dragging === null || dragging === to) return;
    const list = priority.list.map((s) => s.id);
    const [moved] = list.splice(dragging, 1);
    list.splice(to, 0, moved);
    dragging = null;
    saveOrder(list);
  }

  function move(/** @type {number} */ i, /** @type {number} */ by) {
    const j = i + by;
    if (j < 0 || j >= priority.list.length) return;
    const list = priority.list.map((s) => s.id);
    [list[i], list[j]] = [list[j], list[i]];
    saveOrder(list);
  }
</script>

<div class="libs">
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if !libs.length}
    <p class="dim">{t("lib.none")}</p>
  {/if}
  <table class="list">
    <thead>
      <tr><th>{t("lib.name")}</th><th>{t("lib.games")}</th><th>{t("lib.size")}</th><th>{t("lib.duplicates")}</th><th>{t("lib.near")}</th></tr>
    </thead>
    <tbody>
      {#each libs as l (l.path)}
        <tr class:current={lib?.path === l.path}>
          <td><button class="link" onclick={() => choose(l)} title={l.path}>{l.name}</button>{#if l.error}<span class="error"> {l.error}</span>{/if}</td>
          <td class="num">{num(l.games)}</td>
          <td class="num">{l.size}</td>
          <td class="num">{num(l.duplicates)}</td>
          <td class="num">{num(l.nearDuplicates)}</td>
        </tr>
      {/each}
    </tbody>
  </table>

  {#if lib}
    <nav class="tabs">
      {#each ["games", "review", "slice"] as v}
        <button data-walk="lib-{v}" class:current={view === v} aria-current={view === v ? "page" : undefined} onclick={() => set({ library: lib.path, library_view: v, game: null, ...(v === "slice" ? { slice_name: null } : {}) })}>{t(`lib.tab.${v}`)}</button>
      {/each}
      {#each lib.slices.filter((/** @type {any} */ s) => !s.families.length || s.families.includes(family)) as s}
        <button class:current={view === "slice" && editing?.name === s.name} aria-current={view === "slice" && editing?.name === s.name ? "page" : undefined} onclick={() => set({ library: lib.path, library_view: "slice", slice_name: s.name })}>{s.name}{s.materialised ? " ⧉" : ""}</button>
      {/each}
    </nav>
    <form class="bar" role="search" onsubmit={search}>
      <input type="search" bind:value={find} oninput={() => (notFound = "")} placeholder={t("player.find_hint")} aria-label={t("player.find")} />
      <button type="submit" disabled={!find.trim()}>{t("player.find")}</button>
    </form>
    {#if found.length > 1}
      <ul class="found" aria-label={t("player.found")}>
        {#each found as [name, n] (name)}
          <li><button class="link" onclick={() => showPlayer(name)}>{name}</button> <span class="dim">{tn("player.games", n)}</span></li>
        {/each}
      </ul>
    {:else if notFound}<p role="status" class="dim">{notFound}</p>{/if}
    <div class="bar">
      <button onclick={exportLib} title={t("lib.export_hint")}>{t("lib.export")}</button>
      {#if exporting !== null}<JobLine id={exporting} />{/if}
    </div>

    {#if view === "games"}
      {#if game}
        <Replay replay={game} onclose={() => set({ game: null })} onstep={(s) => onstep(game.family, s)} />
      {:else}
        <input type="text" bind:value={player} placeholder={t("db.filter_player")} aria-label={t("db.filter_player")} />
        <GameList {fetch} version={[lib.path, player, lib.games, family]} onplayer={showPlayer} onopen={(r) => openGame(r.id)} />
      {/if}
    {:else if view === "review"}
      <div class="bar">
        <button class="primary" data-walk="lib-dedupe" onclick={async () => (job = await k.libraryDedupe(lib.path).catch((e) => ((error = k.why(e)), null)))}>{t("lib.dedupe")}</button>
        <span class="hint">{t("lib.dedupe_hint")}</span>
      </div>
      {#if job !== null}<JobLine id={job} ondone={load} />{/if}
      {#if review}
        <h3>{t("lib.duplicates")} ({num(lib.duplicates)})</h3>
        <ul class="review">
          {#each review.duplicates as [g, sources]}
            <li>
              <button class="link" onclick={() => openGame(g.id, { library_view: "games" })}>{g.white} – {g.black}, {g.date} ({g.result})</button>
              <small>{sources.join(" · ")}</small>
            </li>
          {/each}
        </ul>
        <h3>{t("lib.near")} ({num(lib.nearDuplicates)})</h3>
        <p class="hint">{t("lib.near_hint")}</p>
        <ul class="review">
          {#each review.near as [short, long]}
            <li>
              <button class="link" onclick={() => openGame(short.id, { library_view: "games" })}>{short.white} – {short.black} ({t("lib.moves", { n: short.moves })})</button>
              ⊂
              <button class="link" onclick={() => openGame(long.id, { library_view: "games" })}>{long.white} – {long.black} ({t("lib.moves", { n: long.moves })})</button>
            </li>
          {/each}
        </ul>
      {/if}
    {:else if view === "slice"}
      {#key `${lib.path}/${editing?.name ?? ""}`}
        <SliceEditor library={lib.path} slice={editing} {family} {engine} {variants} {position} {onstep} onsaved={() => (load(), onslices())} onplayer={showPlayer} />
      {/key}
    {:else if view === "player"}
      {#if game}
        <Replay replay={game} onclose={() => set({ game: null })} onstep={(s) => onstep(game.family, s)} />
      {:else}
        <Player library={lib.path} name={who} onopen={(id) => openGame(id)} onclose={() => set({ library_view: here.view.player_from ?? "games", player: null, player_from: null })} />
      {/if}
    {/if}
  {/if}

  <section class="priority">
    <h3>{t("priority.title")}</h3>
    <p class="hint">{t("priority.hint")}</p>
    <ol>
      {#each priority.list as s, i (s.id)}
        <li
          draggable="true"
          class:dragging={dragging === i}
          ondragstart={() => (dragging = i)}
          ondragover={(e) => e.preventDefault()}
          ondrop={() => drop(i)}
        >
          <span class="grip" aria-hidden="true">⠿</span>
          <span class="name">{s.name}</span>
          <button onclick={() => move(i, -1)} disabled={i === 0} aria-label={t("priority.up", { source: s.name })}>↑</button>
          <button onclick={() => move(i, 1)} disabled={i === priority.list.length - 1} aria-label={t("priority.down", { source: s.name })}>↓</button>
          <button onclick={() => saveOrder(priority.list.filter((x) => x.id !== s.id).map((x) => x.id))} aria-label={t("priority.remove", { source: s.name })}>✕</button>
        </li>
      {/each}
    </ol>
    {#if priority.choices.length}
      <div class="bar">
        <Picker value={newSource || priority.choices[0].id} choices={priority.choices.map((c) => ({ value: c.id, label: c.name }))} label={t("priority.add_hint")} onchange={(v) => (newSource = v)} />
        <button onclick={() => (saveOrder([...priority.list.map((s) => s.id), newSource || priority.choices[0].id]), (newSource = ""))}>{t("priority.add")}</button>
      </div>
    {/if}
    {#if message}<p role="status">{message}</p>{/if}
  </section>
</div>

<style>
  .libs {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }
  .list {
    border-collapse: collapse;
    width: 100%;
    max-width: 48rem;
  }
  th,
  td {
    text-align: start;
    padding: 0.25rem 0.5rem;
    border-bottom: 1px solid var(--border);
  }
  .num {
    text-align: end;
    font-variant-numeric: tabular-nums;
  }
  tr.current {
    background: color-mix(in srgb, var(--sel-bg) 35%, transparent);
  }
  .link {
    background: none;
    border: none;
    padding: 0;
    color: inherit;
    text-decoration: underline;
    text-align: start;
  }
  .tabs,
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    align-items: center;
  }
  .tabs button.current {
    background: var(--sel-bg);
    color: var(--sel-fg);
  }
  input[type="search"] {
    flex: 1 1 14rem;
    max-width: 22rem;
  }
  .found {
    margin: 0;
    padding-inline-start: 1.2rem;
    max-height: 12rem;
    overflow-y: auto;
  }
  .review {
    margin: 0;
    padding-inline-start: 1.2rem;
  }
  .review small {
    display: block;
    color: var(--dim);
  }
  h3 {
    font-size: 1rem;
    margin: 0.6rem 0 0.2rem;
  }
  .hint,
  .dim {
    color: var(--dim);
    font-size: 0.9em;
    margin: 0;
  }
  .priority ol {
    padding: 0;
    list-style: none;
    max-width: 22rem;
    margin: 0.3rem 0;
  }
  .priority li {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.2rem 0.4rem;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    margin-bottom: 0.2rem;
    background: var(--raised);
    cursor: grab;
  }
  .priority li.dragging {
    opacity: 0.5;
  }
  .priority .name {
    flex: 1;
  }
  .priority li button {
    padding: 0 0.4rem;
  }
  .grip {
    color: var(--dim);
  }
  .error {
    color: var(--red);
  }
  @media (max-width: 760px) {
    th:nth-child(4),
    td:nth-child(4),
    th:nth-child(5),
    td:nth-child(5) {
      display: none;
    }
  }
</style>
